use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, State};
use crate::app_state::AppState;

const SYMBOLS_URL: &str = "https://github.com/KiCad/kicad-symbols/archive/refs/heads/master.zip";
const FOOTPRINTS_URL: &str = "https://github.com/KiCad/kicad-footprints/archive/refs/heads/master.zip";
const CANCELLED: &str = "Download cancelled";

#[derive(Debug, Clone, serde::Serialize)]
pub struct DownloadProgress {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

/// Libraries available in the KiCad archives, by name (without `.kicad_sym` / `.pretty`).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct KicadCatalog {
    pub symbols: Vec<String>,
    pub footprints: Vec<String>,
}

type Emit<'a> = &'a (dyn Fn(&str, usize, usize, &str) + Sync);

/// Stops a running KiCad library download or import. It has its own flag, so it does not
/// touch auto-routing.
#[tauri::command]
pub fn cancel_kicad_download(state: State<'_, AppState>) -> Result<(), String> {
    state.library_cancelled.store(true, Ordering::SeqCst);
    Ok(())
}

/// Reads the library names from the KiCad archives. Archives are reused from the local
/// cache when the server says they have not changed.
#[tauri::command]
pub async fn list_kicad_libraries(state: State<'_, AppState>) -> Result<KicadCatalog, String> {
    state.library_cancelled.store(false, Ordering::SeqCst);
    let app_handle = state.app_handle.read().clone();
    let emit = make_emitter(app_handle);
    let dir = cache_dir();
    let sym_zip = fetch_cached(&dir, SYMBOLS_URL, "kicad-symbols", "symbols", &state.library_cancelled, &emit)?;
    let fp_zip = fetch_cached(&dir, FOOTPRINTS_URL, "kicad-footprints", "footprints", &state.library_cancelled, &emit)?;
    emit("done", 0, 0, "Library list ready");
    Ok(KicadCatalog {
        symbols: list_symbol_libs(&sym_zip)?,
        footprints: list_footprint_libs(&fp_zip)?,
    })
}

/// Imports only the selected libraries. Archives come from the cache when possible.
#[tauri::command]
pub async fn download_kicad_libraries(
    state: State<'_, AppState>,
    symbols: Vec<String>,
    footprints: Vec<String>,
) -> Result<String, String> {
    state.library_cancelled.store(false, Ordering::SeqCst);
    if symbols.is_empty() && footprints.is_empty() {
        return Err("Select at least one library".to_string());
    }
    let app_handle = state.app_handle.read().clone();
    let emit = make_emitter(app_handle);
    let dir = cache_dir();
    let temp_dir = std::env::temp_dir().join("tracecraft_kicad_import");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;

    let result = import_selected(&state, &dir, &temp_dir, &symbols, &footprints, &emit).await;
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

async fn import_selected(
    state: &AppState,
    cache: &Path,
    temp_dir: &Path,
    symbols: &[String],
    footprints: &[String],
    emit: Emit<'_>,
) -> Result<String, String> {
    let mut sym_paths = Vec::new();
    if !symbols.is_empty() {
        let zip = fetch_cached(cache, SYMBOLS_URL, "kicad-symbols", "symbols", &state.library_cancelled, emit)?;
        sym_paths = extract_symbol_libs(&zip, symbols, &temp_dir.join("symbols"))?;
    }
    let mut fp_dirs = Vec::new();
    if !footprints.is_empty() {
        let zip = fetch_cached(cache, FOOTPRINTS_URL, "kicad-footprints", "footprints", &state.library_cancelled, emit)?;
        fp_dirs = extract_footprint_libs(&zip, footprints, &temp_dir.join("footprints"))?;
    }

    let repo = state.library.clone();
    let mut total_imported = 0;

    let total_sym = sym_paths.len();
    emit("import_symbols", 0, total_sym, &format!("Importing {} symbol libraries...", total_sym));
    for (i, path) in sym_paths.iter().enumerate() {
        if state.library_cancelled.load(Ordering::SeqCst) {
            emit("cancelled", i, total_sym, "Cancelled by user");
            return Err(CANCELLED.to_string());
        }
        let path_str = path.to_string_lossy().to_string();
        match crate::io::library_import::import_kicad_sym_lib(&path_str) {
            Ok(components) => match repo.save_many(&components).await {
                Ok(n) => total_imported += n,
                Err(e) => tracing::warn!("Failed to save components from {}: {}", path.display(), e),
            },
            Err(e) => tracing::warn!("Failed to import symbol file {}: {}", path.display(), e),
        }
        emit("import_symbols", i + 1, total_sym, &format!("Imported symbols: {}/{}", i + 1, total_sym));
    }

    let total_fp = fp_dirs.len();
    emit("import_footprints", 0, total_fp, &format!("Importing {} footprint libraries...", total_fp));
    for (i, dir) in fp_dirs.iter().enumerate() {
        if state.library_cancelled.load(Ordering::SeqCst) {
            emit("cancelled", i, total_fp, "Cancelled by user");
            return Err(CANCELLED.to_string());
        }
        let dir_str = dir.to_string_lossy().to_string();
        match crate::io::library_import::import_kicad_pretty_lib(&dir_str) {
            Ok(components) => match repo.save_many(&components).await {
                Ok(n) => total_imported += n,
                Err(e) => tracing::warn!("Failed to save components from {}: {}", dir.display(), e),
            },
            Err(e) => tracing::warn!("Failed to import footprint dir {}: {}", dir.display(), e),
        }
        emit("import_footprints", i + 1, total_fp, &format!("Imported footprints: {}/{}", i + 1, total_fp));
    }

    emit("done", total_imported, total_imported, &format!("Import complete! {} components imported.", total_imported));
    Ok(format!("Successfully imported {} components from KiCad libraries", total_imported))
}

fn make_emitter(app_handle: Option<tauri::AppHandle>) -> impl Fn(&str, usize, usize, &str) {
    move |phase: &str, current: usize, total: usize, message: &str| {
        if let Some(ref handle) = app_handle {
            let _ = handle.emit("kicad-download-progress", DownloadProgress {
                phase: phase.to_string(),
                current,
                total,
                message: message.to_string(),
            });
        }
    }
}

fn cache_dir() -> PathBuf {
    PathBuf::from(crate::dirs_or_default()).join("kicad-cache")
}

/// Returns the path of a cached archive, downloading it only when the server has a newer
/// copy. Falls back to the cached copy when the network is unavailable.
fn fetch_cached(
    cache: &Path,
    url: &str,
    cache_name: &str,
    label: &str,
    cancel: &AtomicBool,
    emit: Emit<'_>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let zip_path = cache.join(format!("{cache_name}.zip"));
    let meta_path = cache.join(format!("{cache_name}.meta"));
    let have_cache = zip_path.exists();

    let mut req = ureq::get(url);
    if have_cache {
        let meta = fs::read_to_string(&meta_path).unwrap_or_default();
        for line in meta.lines() {
            if let Some(v) = line.strip_prefix("etag=") {
                req = req.header("If-None-Match", v);
            } else if let Some(v) = line.strip_prefix("last-modified=") {
                req = req.header("If-Modified-Since", v);
            }
        }
    }

    emit("download", 0, 0, &format!("Checking {label} library..."));
    let resp = match req.call() {
        Ok(r) => r,
        Err(e) if have_cache => {
            tracing::warn!("Could not reach {url}, using cached {label} library: {e}");
            emit("download", 1, 1, &format!("Offline: using cached {label} library"));
            return Ok(zip_path);
        }
        Err(e) => return Err(format!("Failed to download {label}: {e}")),
    };

    if resp.status().as_u16() == 304 && have_cache {
        emit("download", 1, 1, &format!("{label} library is up to date (cached)"));
        return Ok(zip_path);
    }

    let total: usize = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut new_meta = String::new();
    if let Some(v) = resp.headers().get("etag").and_then(|v| v.to_str().ok()) {
        new_meta.push_str(&format!("etag={v}\n"));
    }
    if let Some(v) = resp.headers().get("last-modified").and_then(|v| v.to_str().ok()) {
        new_meta.push_str(&format!("last-modified={v}\n"));
    }

    let part = cache.join(format!("{cache_name}.zip.part"));
    {
        let mut reader = resp.into_body().into_reader();
        let mut out = std::io::BufWriter::new(fs::File::create(&part).map_err(|e| e.to_string())?);
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = 0usize;
        let mut last_emit = 0usize;
        loop {
            if cancel.load(Ordering::SeqCst) {
                drop(out);
                let _ = fs::remove_file(&part);
                emit("cancelled", done, total, "Cancelled by user");
                return Err(CANCELLED.to_string());
            }
            let n = reader.read(&mut buf).map_err(|e| format!("Download of {label} interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n;
            if done - last_emit >= 1 << 20 {
                last_emit = done;
                emit("download", done, total, &format!("Downloading {label} library... {} MB", done >> 20));
            }
        }
        out.flush().map_err(|e| e.to_string())?;
    }

    if zip::ZipArchive::new(fs::File::open(&part).map_err(|e| e.to_string())?).is_err() {
        let _ = fs::remove_file(&part);
        return Err(format!("Downloaded {label} library is not a valid archive"));
    }
    fs::rename(&part, &zip_path).map_err(|e| e.to_string())?;
    if new_meta.is_empty() {
        let _ = fs::remove_file(&meta_path);
    } else {
        fs::write(&meta_path, new_meta).map_err(|e| e.to_string())?;
    }
    Ok(zip_path)
}

/// Archive entry path without its top folder, e.g. `kicad-symbols-master/Device.kicad_sym`
/// becomes `Device.kicad_sym`. Entries with unsafe paths are dropped.
fn inside_top(entry: &Path) -> Option<PathBuf> {
    if entry.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        return None;
    }
    let rest: PathBuf = entry.components().skip(1).collect();
    if rest.as_os_str().is_empty() { None } else { Some(rest) }
}

fn open_archive(zip_path: &Path) -> Result<zip::ZipArchive<fs::File>, String> {
    let f = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(f).map_err(|e| e.to_string())
}

/// Names of the `.kicad_sym` files at the top level of the symbols archive.
fn list_symbol_libs(zip_path: &Path) -> Result<Vec<String>, String> {
    let mut archive = open_archive(zip_path)?;
    let mut names = BTreeSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let Some(rest) = inside_top(&enclosed) else { continue };
        if rest.components().count() == 1 && rest.extension().map_or(false, |e| e == "kicad_sym") {
            if let Some(stem) = rest.file_stem() {
                names.insert(stem.to_string_lossy().to_string());
            }
        }
    }
    Ok(names.into_iter().collect())
}

/// Names of the `.pretty` footprint folders in the footprints archive.
fn list_footprint_libs(zip_path: &Path) -> Result<Vec<String>, String> {
    let mut archive = open_archive(zip_path)?;
    let mut names = BTreeSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let Some(rest) = inside_top(&enclosed) else { continue };
        let mut comps = rest.components();
        let first = comps.next().map(|c| PathBuf::from(c.as_os_str()));
        if let (Some(first), Some(_)) = (first, comps.next()) {
            if first.extension().map_or(false, |e| e == "pretty") {
                if let Some(stem) = first.file_stem() {
                    names.insert(stem.to_string_lossy().to_string());
                }
            }
        }
    }
    Ok(names.into_iter().collect())
}

/// Extracts the selected `.kicad_sym` files into `out_dir`.
fn extract_symbol_libs(zip_path: &Path, names: &[String], out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let wanted: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let mut archive = open_archive(zip_path)?;
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut out_paths = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let Some(rest) = inside_top(&enclosed) else { continue };
        let is_wanted = rest.components().count() == 1
            && rest.extension().map_or(false, |e| e == "kicad_sym")
            && rest.file_stem().map_or(false, |s| wanted.contains(s.to_string_lossy().as_ref()));
        if !is_wanted {
            continue;
        }
        let target = out_dir.join(&rest);
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        out_paths.push(target);
    }
    Ok(out_paths)
}

/// Extracts the selected `.pretty` folders into `out_dir` and returns their paths.
fn extract_footprint_libs(zip_path: &Path, names: &[String], out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let wanted: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let mut archive = open_archive(zip_path)?;
    let mut dirs = BTreeSet::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let Some(rest) = inside_top(&enclosed) else { continue };
        let mut comps = rest.components();
        let Some(first) = comps.next() else { continue };
        let first_name = PathBuf::from(first.as_os_str());
        let is_wanted = first_name.extension().map_or(false, |e| e == "pretty")
            && first_name.file_stem().map_or(false, |s| wanted.contains(s.to_string_lossy().as_ref()));
        if !is_wanted {
            continue;
        }
        let pretty_dir = out_dir.join(&first_name);
        let target = out_dir.join(&rest);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        dirs.insert(pretty_dir);
    }
    Ok(dirs.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicBool;

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts: zip::write::SimpleFileOptions = Default::default();
            for (name, body) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(body.as_bytes()).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    fn test_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tc_dl_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn no_emit(_: &str, _: usize, _: usize, _: &str) {}

    fn archive_on_disk(dir: &Path, name: &str, entries: &[(&str, &str)]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, make_zip(entries)).unwrap();
        p
    }

    #[test]
    fn lists_top_level_symbols_and_pretty_folders_only() {
        let dir = test_dir("list");
        let sym = archive_on_disk(&dir, "s.zip", &[
            ("kicad-symbols-master/Device.kicad_sym", "x"),
            ("kicad-symbols-master/Amplifier.kicad_sym", "x"),
            ("kicad-symbols-master/README.md", "x"),
            ("kicad-symbols-master/sub/Hidden.kicad_sym", "x"),
            ("../evil.kicad_sym", "x"),
        ]);
        assert_eq!(list_symbol_libs(&sym).unwrap(), vec!["Amplifier", "Device"]);

        let fp = archive_on_disk(&dir, "f.zip", &[
            ("kicad-footprints-master/Resistor_SMD.pretty/R_0603.kicad_mod", "x"),
            ("kicad-footprints-master/Resistor_SMD.pretty/R_0805.kicad_mod", "x"),
            ("kicad-footprints-master/Package_SO.pretty/SOIC-8.kicad_mod", "x"),
            ("kicad-footprints-master/README.md", "x"),
        ]);
        assert_eq!(list_footprint_libs(&fp).unwrap(), vec!["Package_SO", "Resistor_SMD"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_only_selected_libraries() {
        let dir = test_dir("extract");
        let sym = archive_on_disk(&dir, "s.zip", &[
            ("kicad-symbols-master/Device.kicad_sym", "device"),
            ("kicad-symbols-master/Amplifier.kicad_sym", "amp"),
        ]);
        let out = dir.join("out");
        let paths = extract_symbol_libs(&sym, &["Device".to_string()], &out).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "device");
        assert!(!out.join("Amplifier.kicad_sym").exists());

        let fp = archive_on_disk(&dir, "f.zip", &[
            ("kicad-footprints-master/Resistor_SMD.pretty/R_0603.kicad_mod", "r"),
            ("kicad-footprints-master/Package_SO.pretty/SOIC-8.kicad_mod", "p"),
        ]);
        let dirs = extract_footprint_libs(&fp, &["Resistor_SMD".to_string()], &dir.join("fp")).unwrap();
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].join("R_0603.kicad_mod").exists());
        assert!(!dir.join("fp/Package_SO.pretty").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Serves `body` with an ETag. Answers 304 when the client sends the matching If-None-Match.
    fn serve(listener: TcpListener, body: Vec<u8>, requests: usize) {
        std::thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let Ok(mut stream) = stream else { continue };
                let mut req = Vec::new();
                let mut byte = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") {
                    if std::io::Read::read(&mut stream, &mut byte).unwrap_or(0) == 0 { break; }
                    req.push(byte[0]);
                }
                let text = String::from_utf8_lossy(&req).to_string();
                if text.contains("If-None-Match: \"v1\"") {
                    let _ = stream.write_all(b"HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n");
                } else {
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                }
            }
        });
    }

    #[test]
    fn cache_is_reused_after_304_and_used_offline() {
        let dir = test_dir("cache");
        let body = make_zip(&[("kicad-symbols-master/Device.kicad_sym", "d")]);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/archive.zip", listener.local_addr().unwrap());
        serve(listener, body.clone(), 2);
        let cancel = AtomicBool::new(false);

        let first = fetch_cached(&dir, &url, "kicad-symbols", "symbols", &cancel, &no_emit).unwrap();
        assert_eq!(fs::read(&first).unwrap(), body);
        assert!(fs::read_to_string(dir.join("kicad-symbols.meta")).unwrap().contains("etag=\"v1\""));

        // Second call sends If-None-Match; the server answers 304 and the cached file is used.
        let second = fetch_cached(&dir, &url, "kicad-symbols", "symbols", &cancel, &no_emit).unwrap();
        assert_eq!(fs::read(&second).unwrap(), body);

        // With no network at all, the cached copy is still returned.
        let offline = fetch_cached(&dir, "http://127.0.0.1:1/archive.zip", "kicad-symbols", "symbols", &cancel, &no_emit).unwrap();
        assert_eq!(fs::read(&offline).unwrap(), body);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_stops_download_and_keeps_no_partial_file() {
        let dir = test_dir("cancel");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/archive.zip", listener.local_addr().unwrap());
        serve(listener, make_zip(&[("kicad-symbols-master/Device.kicad_sym", "d")]), 1);
        let cancel = AtomicBool::new(true);
        let err = fetch_cached(&dir, &url, "kicad-symbols", "symbols", &cancel, &no_emit).unwrap_err();
        assert_eq!(err, CANCELLED);
        assert!(!dir.join("kicad-symbols.zip").exists());
        assert!(!dir.join("kicad-symbols.zip.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
