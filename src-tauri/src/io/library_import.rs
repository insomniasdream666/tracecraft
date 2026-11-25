use crate::model::library::*;
use std::collections::HashMap;

/// Import from a KiCad sym-lib file.
///
/// Only top-level `symbol` entries become components. KiCad nests unit
/// graphics as `R_0_1` / `R_1_1` children, which are merged into their parent.
/// A symbol with `(extends "Parent")` borrows pins and graphics from its parent
/// in the same file.
pub fn import_kicad_sym_lib(path: &str) -> Result<Vec<Component>, String> {
    use super::kicad_sch::{child_str, find_all, find_at, find_attr, find_attr_float, get_str, parse_sexpr, Sexpr};
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let parsed = parse_sexpr(&text)?;
    let root = Sexpr::List(parsed);
    let file_name = file_name_of(path);
    let mut components = Vec::new();

    let top = top_level_symbols(&root);
    let by_name: HashMap<&str, &Sexpr> = top
        .iter()
        .filter_map(|s| get_str(s, 1).map(|n| (n, *s)))
        .collect();

    for sym_expr in &top {
        let name = match get_str(sym_expr, 1) {
            Some(n) => n,
            None => continue,
        };
        let source = geometry_source(sym_expr, &by_name);
        let mut pins = Vec::new();
        let mut body = Vec::new();

        for pin_expr in find_all(source, "pin") {
            let pin_name = child_str(pin_expr, "name").unwrap_or_default();
            let pin_num = child_str(pin_expr, "number").unwrap_or_default();
            let pos = find_at(pin_expr).unwrap_or((0.0, 0.0));
            let length = find_attr_float(pin_expr, "length").unwrap_or(2.54);
            let el_type = match get_str(pin_expr, 1).unwrap_or("") {
                "input" => PinType::Input,
                "output" => PinType::Output,
                "bidirectional" => PinType::Bidirectional,
                "passive" => PinType::Passive,
                "power_in" => PinType::Power,
                "power_out" => PinType::Power,
                "open_collector" => PinType::OpenCollector,
                "open_emitter" => PinType::OpenEmitter,
                "not_connected" => PinType::NotConnected,
                _ => PinType::Passive,
            };
            pins.push(PinDef {
                name: pin_name,
                number: pin_num,
                position: crate::model::geometry::Point { x: pos.0, y: pos.1 },
                length,
                electrical_type: el_type,
            });
        }

        for rect_expr in find_all(source, "rectangle") {
            let start = find_attr(rect_expr, "start").unwrap_or((0.0, 0.0));
            let end = find_attr(rect_expr, "end").unwrap_or((0.0, 0.0));
            let w = (end.0 - start.0).abs();
            let h = (end.1 - start.1).abs();
            let x = start.0.min(end.0);
            let y = start.1.min(end.1);
            body.push(SymbolGraphics::Rectangle {
                position: crate::model::geometry::Point { x, y },
                size: crate::model::geometry::Size { width: w, height: h },
                fill: "none".into(),
                stroke: "#000".into(),
            });
        }

        let mut parameters = HashMap::new();
        parameters.insert(SOURCE_KEY.to_string(), format!("kicad-sym:{}:{}", file_name, name));

        let category = guess_category(name);
        components.push(Component {
            id: ComponentId(uuid::Uuid::new_v4()),
            name: name.to_string(),
            description: format!("Imported from {}", path),
            manufacturer: None,
            category: Some(category),
            symbol: SymbolDef { pins, body, origin: crate::model::geometry::Point::new(0.0, 0.0) },
            footprint: FootprintDef::default(),
            model_3d: None,
            parameters,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        });
    }

    Ok(components)
}

/// The `symbol` entries directly inside the library's root list.
fn top_level_symbols(root: &super::kicad_sch::Sexpr) -> Vec<&super::kicad_sch::Sexpr> {
    use super::kicad_sch::Sexpr;
    let mut out = Vec::new();
    if let Sexpr::List(libs) = root {
        for lib in libs {
            if let Sexpr::List(children) = lib {
                for child in children {
                    if let Sexpr::List(inner) = child {
                        if matches!(inner.first(), Some(Sexpr::Str(t)) if t == "symbol") {
                            out.push(child);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Follows `extends` links (up to 8 levels) until a symbol that has its own pins.
fn geometry_source<'a>(
    sym: &'a super::kicad_sch::Sexpr,
    by_name: &HashMap<&str, &'a super::kicad_sch::Sexpr>,
) -> &'a super::kicad_sch::Sexpr {
    use super::kicad_sch::{child_str, find_all};
    let mut current = sym;
    for _ in 0..8 {
        if !find_all(current, "pin").is_empty() {
            return current;
        }
        match child_str(current, "extends").and_then(|p| by_name.get(p.as_str())) {
            Some(parent) => current = *parent,
            None => break,
        }
    }
    current
}

fn file_name_of(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

/// Import from a CSV BOM (e.g. DigiKey, Mouser export).
/// Expects columns: Reference, Value, Manufacturer, PartNumber, Category
pub fn import_csv_bom(path: &str) -> Result<Vec<Component>, String> {
    let mut rdr = csv::Reader::from_path(path).map_err(|e| e.to_string())?;
    let mut components = Vec::new();

    for result in rdr.records() {
        let record = result.map_err(|e| e.to_string())?;
        let name = record.get(1).unwrap_or("").to_string();
        let manufacturer = record.get(2).map(|s| s.to_string());
        let part_number = record.get(3).unwrap_or("").to_string();
        let category = record.get(4).unwrap_or("misc").to_string();

        if name.is_empty() { continue; }

        components.push(Component {
            id: ComponentId(uuid::Uuid::new_v4()),
            name: if part_number.is_empty() { name.clone() } else { format!("{} ({})", name, part_number) },
            description: format!("Imported from {}", path),
            manufacturer,
            category: Some(category),
            symbol: SymbolDef::default(),
            footprint: FootprintDef::default(),
            model_3d: None,
            parameters: {
                let mut m = HashMap::new();
                m.insert("part_number".into(), part_number);
                m
            },
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        });
    }

    Ok(components)
}

/// Import from a KiCad .kicad_mod footprint file or .pretty directory.
pub fn import_kicad_pretty_lib(path: &str) -> Result<Vec<Component>, String> {
    let path_meta = std::fs::metadata(path).map_err(|e| e.to_string())?;

    let entries: Vec<(String, FootprintDef, Option<Model3D>)> = if path_meta.is_dir() {
        super::kicad_pcb::import_kicad_pretty_directory(path)?
    } else {
        let (name, fp_def, model) = super::kicad_pcb::parse_kicad_mod(path)?;
        vec![(name, fp_def, model)]
    };

    let mut components = Vec::new();
    for (name, fp_def, model_3d) in entries {
        let category = guess_category(&name);
        let mut parameters = HashMap::new();
        parameters.insert(SOURCE_KEY.to_string(), format!("kicad-fp:{}:{}", file_name_of(path), name));
        components.push(Component {
            id: ComponentId(uuid::Uuid::new_v4()),
            name,
            description: format!("Imported footprint from {}", path),
            manufacturer: None,
            category: Some(category),
            symbol: SymbolDef::default(),
            footprint: fp_def,
            model_3d,
            parameters,
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        });
    }

    Ok(components)
}

/// Guesses a category from whole words in a part name.
/// Short prefixes such as R, C, L and Q only count as the first word
/// (R_0603, C_Small, Q_NPN_BEC), so names like LM317 are not misclassified.
fn guess_category(name: &str) -> String {
    let lower = name.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let first = tokens.first().copied().unwrap_or("");
    let any = |words: &[&str]| tokens.iter().any(|t| words.contains(t));

    if first == "r" || any(&["resistor"]) { "resistor".into() }
    else if first == "c" || any(&["capacitor"]) { "capacitor".into() }
    else if first == "l" || any(&["inductor"]) { "inductor".into() }
    else if any(&["diode", "led", "zener", "schottky"]) { "diode".into() }
    else if first == "q" || any(&["transistor", "mosfet", "bjt"]) { "transistor".into() }
    else if any(&["ic", "chip", "mcu", "microcontroller", "opamp"]) { "ic".into() }
    else if any(&["connector", "header", "jack", "conn"]) { "connector".into() }
    else if any(&["regulator", "ldo"]) { "power".into() }
    else if any(&["sensor", "temp"]) { "sensor".into() }
    else if any(&["relay", "switch", "buzzer"]) { "electromechanical".into() }
    else { "misc".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_uses_whole_words() {
        assert_eq!(guess_category("R"), "resistor");
        assert_eq!(guess_category("R_Small"), "resistor");
        assert_eq!(guess_category("C_0603"), "capacitor");
        assert_eq!(guess_category("LED_Red"), "diode");
        assert_eq!(guess_category("Q_NPN_BEC"), "transistor");
        assert_eq!(guess_category("Conn_01x02"), "connector");
        assert_eq!(guess_category("LM317"), "misc");
        assert_eq!(guess_category("ATmega328P"), "misc");
        assert_eq!(guess_category("Crystal"), "misc");
    }

    fn write_lib(name: &str, body: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tc_sym_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn sym_import_skips_units_resolves_extends_and_reads_pins() {
        let lib = r#"(kicad_symbol_lib (version 20231120)
          (symbol "R" (pin_numbers hide)
            (symbol "R_0_1" (rectangle (start -1 -2) (end 1 2)))
            (symbol "R_1_1"
              (pin passive line (at 0 3.81 270) (length 1.27)
                (name "~" (effects (font (size 1 1))))
                (number "1" (effects (font (size 1 1)))))
              (pin passive line (at 0 -3.81 90) (length 1.27)
                (name "~" (effects (font (size 1 1))))
                (number "2" (effects (font (size 1 1))))))
          )
          (symbol "R_Small" (extends "R"))
          (symbol "1N4148" (pin passive line (at 0 0 0) (length 2.54)
                (name "A" (effects (font (size 1 1))))
                (number "2" (effects (font (size 1 1)))))))"#;
        let path = write_lib("Device.kicad_sym", lib);
        let comps = import_kicad_sym_lib(path.to_str().unwrap()).unwrap();

        let names: Vec<&str> = comps.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["R", "R_Small", "1N4148"], "units must not be separate parts");

        let r = &comps[0];
        assert_eq!(r.symbol.pins.len(), 2);
        assert_eq!(r.symbol.pins[0].number, "1");
        assert_eq!(r.symbol.pins[0].length, 1.27);
        assert_eq!(r.symbol.body.len(), 1, "unit graphics are merged into the parent");

        let small = &comps[1];
        assert_eq!(small.symbol.pins.len(), 2, "extends pulls pins from the parent");

        assert_eq!(comps[2].name, "1N4148");
        assert_eq!(comps[2].symbol.pins[0].name, "A");

        assert_eq!(
            r.parameters.get(SOURCE_KEY).map(String::as_str),
            Some("kicad-sym:Device.kicad_sym:R")
        );
    }
}
