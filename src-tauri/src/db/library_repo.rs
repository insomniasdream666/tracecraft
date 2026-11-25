use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Mutex;
use crate::model::library::*;

pub struct SqliteComponentRepository {
    conn: Mutex<Connection>,
}

impl SqliteComponentRepository {
    pub fn new(conn: Connection) -> Self {
        Self { conn: Mutex::new(conn) }
    }
}

/// Turns free text into a safe FTS5 query. Each word is quoted, so quotes,
/// dashes and other operators in user input cannot break the MATCH syntax.
fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split_whitespace()
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    if terms.is_empty() { None } else { Some(terms.join(" ")) }
}

fn row_to_summary(row: &rusqlite::Row) -> rusqlite::Result<ComponentSummary> {
    let id_str: String = row.get(0)?;
    Ok(ComponentSummary {
        id: ComponentId(uuid::Uuid::parse_str(&id_str).unwrap_or(uuid::Uuid::nil())),
        name: row.get(1)?,
        description: row.get(2)?,
        category: row.get(3)?,
        manufacturer: row.get(4)?,
    })
}

/// Writes one component. A component whose source key is already stored keeps
/// that row's id, so schematic symbols that reference it still resolve.
fn save_row(conn: &Connection, component: &Component) -> Result<(), String> {
    let now = chrono::Utc::now().to_rfc3339();
    let source_key = component.parameters.get(SOURCE_KEY).cloned();
    let mut parameters = component.parameters.clone();
    parameters.remove(SOURCE_KEY);

    let existing_id: Option<String> = match &source_key {
        Some(key) => conn
            .query_row(
                "SELECT id FROM components WHERE source_key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?,
        None => None,
    };
    let id = existing_id.unwrap_or_else(|| component.id.0.to_string());

    conn.execute(
        "INSERT INTO components (id, name, description, manufacturer, category,
         symbol_json, footprint_json, model_3d_json, parameters_json, created_at, updated_at, source_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(id) DO UPDATE SET
         name=excluded.name, description=excluded.description,
         manufacturer=excluded.manufacturer, category=excluded.category,
         symbol_json=excluded.symbol_json, footprint_json=excluded.footprint_json,
         model_3d_json=excluded.model_3d_json, parameters_json=excluded.parameters_json,
         updated_at=excluded.updated_at, source_key=excluded.source_key",
        params![
            id,
            component.name,
            component.description,
            component.manufacturer,
            component.category,
            serde_json::to_string(&component.symbol).unwrap_or_default(),
            serde_json::to_string(&component.footprint).unwrap_or_default(),
            component.model_3d.as_ref().map(|m| serde_json::to_string(m).unwrap_or_default()),
            serde_json::to_string(&parameters).unwrap_or_default(),
            now, now,
            source_key,
        ],
    ).map_err(|e| e.to_string())?;

    Ok(())
}

#[async_trait::async_trait]
impl ComponentRepository for SqliteComponentRepository {
    async fn search(&self, query: &SearchQuery) -> Result<Vec<ComponentSummary>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let offset = (query.page * query.per_page) as i64;
        let limit = query.per_page as i64;

        let rows = match fts_query(&query.text) {
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, name, description, category, manufacturer
                     FROM components
                     WHERE (?1 IS NULL OR category = ?1)
                     ORDER BY name LIMIT ?2 OFFSET ?3"
                ).map_err(|e| e.to_string())?;
                let mapped = stmt.query_map(
                    params![query.category, limit, offset],
                    row_to_summary,
                ).map_err(|e| e.to_string())?;
                mapped.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            }
            Some(fts) => {
                let mut stmt = conn.prepare(
                    "SELECT c.id, c.name, c.description, c.category, c.manufacturer
                     FROM components c
                     JOIN components_fts fts ON c.rowid = fts.rowid
                     WHERE components_fts MATCH ?1
                     AND (?2 IS NULL OR c.category = ?2)
                     ORDER BY rank LIMIT ?3 OFFSET ?4"
                ).map_err(|e| e.to_string())?;
                let mapped = stmt.query_map(
                    params![fts, query.category, limit, offset],
                    row_to_summary,
                ).map_err(|e| e.to_string())?;
                mapped.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            }
        };

        Ok(rows)
    }

    async fn get_by_id(&self, id: ComponentId) -> Result<Option<Component>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, manufacturer, category,
                    symbol_json, footprint_json, model_3d_json,
                    parameters_json, created_at, updated_at, source_key
             FROM components WHERE id = ?1"
        ).map_err(|e| e.to_string())?;

        let mut rows = stmt.query_map(params![id.0.to_string()], |row| {
            let id_str: String = row.get(0)?;
            let uuid = uuid::Uuid::parse_str(&id_str)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            let mut parameters: std::collections::HashMap<String, String> =
                serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default();
            if let Some(key) = row.get::<_, Option<String>>(11)? {
                parameters.insert(SOURCE_KEY.into(), key);
            }
            Ok(Component {
                id: ComponentId(uuid),
                name: row.get(1)?,
                description: row.get(2)?,
                manufacturer: row.get(3)?,
                category: row.get(4)?,
                symbol: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
                footprint: serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_default(),
                model_3d: row.get::<_, Option<String>>(7)?.and_then(|s| serde_json::from_str(&s).ok()),
                parameters,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        }).map_err(|e| e.to_string())?;

        rows.next().transpose().map_err(|e| e.to_string())
    }

    async fn save(&self, component: &Component) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        save_row(&conn, component)
    }

    async fn save_many(&self, components: &[Component]) -> Result<usize, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for component in components {
            save_row(&tx, component)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(components.len())
    }

    async fn delete(&self, id: ComponentId) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM components WHERE id = ?1", params![id.0.to_string()])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn get_categories(&self) -> Result<Vec<Category>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare("SELECT id, name, parent_id FROM categories ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(Category {
                id: row.get(0)?,
                name: row.get(1)?,
                parent_id: row.get(2)?,
            })
        }).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn repo() -> SqliteComponentRepository {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();
        SqliteComponentRepository::new(conn)
    }

    fn component(name: &str, source: Option<&str>) -> Component {
        let mut parameters = HashMap::new();
        if let Some(s) = source {
            parameters.insert(SOURCE_KEY.to_string(), s.to_string());
        }
        Component {
            id: ComponentId(uuid::Uuid::new_v4()),
            name: name.to_string(),
            description: "test part".into(),
            manufacturer: None,
            category: Some("resistor".into()),
            symbol: SymbolDef::default(),
            footprint: FootprintDef::default(),
            model_3d: None,
            parameters,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery { text: text.into(), category: None, page: 0, per_page: 50 }
    }

    #[test]
    fn reimport_with_same_source_key_updates_instead_of_duplicating() {
        futures::executor::block_on(async {
            let r = repo();
            let first = component("R", Some("kicad-sym:Device.kicad_sym:R"));
            let second = component("R", Some("kicad-sym:Device.kicad_sym:R"));
            r.save_many(&[first.clone()]).await.unwrap();
            r.save_many(&[second]).await.unwrap();

            let all = r.search(&query("")).await.unwrap();
            assert_eq!(all.len(), 1);
            assert_eq!(all[0].id.0, first.id.0, "re-import keeps the original id");
            let loaded = r.get_by_id(first.id).await.unwrap().unwrap();
            assert_eq!(loaded.parameters.get(SOURCE_KEY).map(String::as_str), Some("kicad-sym:Device.kicad_sym:R"));
        });
    }

    #[test]
    fn search_survives_fts_operator_characters() {
        futures::executor::block_on(async {
            let r = repo();
            r.save_many(&[component("LM317 regulator", None)]).await.unwrap();
            for text in ["\"", "R-", "AND", "NOT (", "lm317*", "a\"b"] {
                assert!(r.search(&query(text)).await.is_ok(), "query {:?} failed", text);
            }
            assert_eq!(r.search(&query("regulator")).await.unwrap().len(), 1);
        });
    }

    #[test]
    fn fts_query_quotes_each_word() {
        assert_eq!(fts_query("  ").as_deref(), None);
        assert_eq!(fts_query("a\"b c").as_deref(), Some("\"a\"\"b\" \"c\""));
    }
}
