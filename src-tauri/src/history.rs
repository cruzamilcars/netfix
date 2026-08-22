//! Historial: caché DNS y bases de datos de historial de navegadores.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;

use crate::net_ops::{read_output_file, run_capture_silent, temp_path};

#[derive(Serialize)]
pub struct DnsEntry {
    pub name: String,
    pub record_type: String,
    pub value: String,
}

#[derive(Serialize)]
pub struct BrowserEntry {
    pub name: String,
    pub url: String,
    pub title: String,
    pub last_visit: Option<String>,
}

#[derive(Serialize)]
pub struct BrowserInfo {
    pub id: String,
    pub label: String,
    pub path: String,
}

static HISTORY_LOCK: Mutex<()> = Mutex::new(());

// ────────────────────────────── Caché DNS ────

#[tauri::command]
pub fn get_dns_cache() -> Result<Vec<DnsEntry>, String> {
    let os = crate::net_ops::RunningOs::detect();
    match os {
        crate::net_ops::RunningOs::Windows => {
            let out = temp_path("netfix_dns", "log");
            let code = run_capture_silent(&["ipconfig", "/displaydns"], &out);
            if code.is_err() {
                return Err("No se pudo leer la caché DNS (ipconfig /displaydns falló).".into());
            }
            let content = read_output_file(&out);
            let mut entries = Vec::new();
            let mut current: Option<DnsEntry> = None;
            for line in content.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('-') {
                    continue;
                }
                if t.starts_with("Record Name") {
                    if let Some(entry) = current.take() {
                        entries.push(entry);
                    }
                    if let Some(colon) = t.find(':') {
                        current = Some(DnsEntry {
                            name: t[colon + 1..].trim().to_string(),
                            record_type: String::new(),
                            value: String::new(),
                        });
                    }
                } else if let Some(entry) = current.as_mut() {
                    if let Some(colon) = t.find(':') {
                        let key = t[..colon].trim().to_lowercase();
                        let value = t[colon + 1..].trim().to_string();
                        match key.as_str() {
                            "record type" => entry.record_type = value,
                            "a (host) record" | "aaaa (host) record" | "cname record" => {
                                if !value.is_empty() {
                                    entry.value = value;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            Ok(entries)
        }
        crate::net_ops::RunningOs::Macos => {
            // macOS no expone una caché DNS consultable; informamos.
            Err(
                "macOS no permite consultar la caché DNS del sistema (Apple la gestiona internamente).\n\
                 Puedes reiniciar mDNSResponder con permisos de administrador desde la pestaña Acciones."
                    .into(),
            )
        }
        crate::net_ops::RunningOs::Linux => {
            // systemd-resolved es lo habitual; si no existe, devolvemos lista vacía.
            let resolv = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
            if resolv.contains("systemd-resolved") || resolv.contains("127.0.0.53") {
                if let Ok(content) = fs::read_to_string("/run/systemd/resolve/stub-resolv.conf") {
                    let mut entries = Vec::new();
                    for line in content.lines() {
                        if let Some(rest) = line.trim().strip_prefix("nameserver") {
                            entries.push(DnsEntry {
                                name: "Servidor DNS".into(),
                                record_type: "system".into(),
                                value: rest.trim().to_string(),
                            });
                        }
                    }
                    return Ok(entries);
                }
            }
            Ok(Vec::new())
        }
        crate::net_ops::RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

// ────────────────────────────── Navegadores ────

fn browsers() -> Vec<BrowserInfo> {
    let mut out = Vec::new();
    let home = dirs_home();

    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let candidates = [
            ("chrome", "Google Chrome", format!("{}\\Google\\Chrome\\User Data", local)),
            ("edge", "Microsoft Edge", format!("{}\\Microsoft\\Edge\\User Data", local)),
            ("brave", "Brave", format!("{}\\BraveSoftware\\Brave-Browser\\User Data", local)),
            ("opera", "Opera", format!("{}\\Opera Software\\Opera Stable", local)),
            ("chromium", "Chromium", format!("{}\\Chromium\\User Data", local)),
            ("vivaldi", "Vivaldi", format!("{}\\Vivaldi\\User Data", local)),
        ];
        for (id, label, dir) in candidates {
            if Path::new(&format!("{dir}\\Default\\History")).exists() {
                out.push(BrowserInfo { id: id.into(), label: label.into(), path: format!("{dir}\\Default\\History") });
            }
        }
        // Edge/Chrome usan "Default" o perfiles numerados; el primero basta para el historial principal.
    }

    #[cfg(target_os = "macos")]
    {
        let home = dirs_home();
        let candidates = [
            ("chrome", "Google Chrome", format!("{home}/Library/Application Support/Google/Chrome/Default/History")),
            ("safari", "Safari", format!("{home}/Library/Safari/History.db")),
            ("firefox", "Firefox", format!("{home}/Library/Application Support/Firefox")),
            ("edge", "Microsoft Edge", format!("{home}/Library/Application Support/Microsoft Edge/Default/History")),
            ("brave", "Brave", format!("{home}/Library/Application Support/BraveSoftware/Brave-Browser/Default/History")),
        ];
        for (id, label, path) in candidates {
            if Path::new(&path).exists() {
                out.push(BrowserInfo { id: id.into(), label: label.into(), path });
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let home = dirs_home();
        let candidates = [
            ("chrome", "Google Chrome", format!("{home}/.config/google-chrome/Default/History")),
            ("chromium", "Chromium", format!("{home}/.config/chromium/Default/History")),
            ("firefox", "Firefox", format!("{home}/.mozilla/firefox")),
            ("brave", "Brave", format!("{home}/.config/BraveSoftware/Brave-Browser/Default/History")),
            ("edge", "Microsoft Edge", format!("{home}/.config/microsoft-edge/Default/History")),
        ];
        for (id, label, path) in candidates {
            if Path::new(&path).exists() {
                out.push(BrowserInfo { id: id.into(), label: label.into(), path });
            }
        }
    }

    let _ = home;
    out
}

fn dirs_home() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_browsers() -> Result<Vec<BrowserInfo>, String> {
    let mut found = browsers();
    if found.is_empty() {
        return Err(
            "No se encontraron bases de historial de navegadores compatibles.\n\
             Nota: el modo incógnito no deja historial en disco."
                .into(),
        );
    }
    found.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(found)
}

/// Copia una base SQLite (y sus -wal/-shm/-journal) a temp para poder leerla
/// aunque el navegador la tenga bloqueada. Se borra sola al soltar (Drop).
struct DbCopy {
    path: PathBuf,
    temps: Vec<PathBuf>,
}

impl Drop for DbCopy {
    fn drop(&mut self) {
        for t in &self.temps {
            let _ = fs::remove_file(t);
        }
    }
}

fn snapshot_db(src: &Path) -> Result<DbCopy, String> {
    use std::time::{SystemTime, UNIX_EPOCH};

    let fname = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Ruta de base inválida".to_string())?;
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dst = std::env::temp_dir().join(format!("netfix_dbcopy_{unique}_{fname}"));

    fs::copy(src, &dst).map_err(|e| {
        format!(
            "No se pudo copiar la base {} (¿está el navegador abierto?): {e}",
            src.display()
        )
    })?;

    let mut temps = vec![dst.clone()];
    for suffix in ["-wal", "-shm", "-journal"] {
        let side = PathBuf::from(format!("{}{}", src.display(), suffix));
        if side.exists() {
            let dst_side = PathBuf::from(format!("{}{}", dst.display(), suffix));
            if fs::copy(&side, &dst_side).is_ok() {
                temps.push(dst_side);
            }
        }
    }

    Ok(DbCopy { path: dst, temps })
}

fn open_read_only(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))
}

fn chromium_history(path: &Path, label: &str) -> Result<Vec<BrowserEntry>, String> {
    let copy = snapshot_db(path)?;
    let conn = open_read_only(&copy.path)?;

    let mut stmt = conn
        .prepare(
            "SELECT url, title, last_visit_time FROM urls
             WHERE last_visit_time > 0
             ORDER BY last_visit_time DESC LIMIT 200",
        )
        .map_err(|e| format!("Base de {label} inválida: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let last_visit_time: i64 = row.get(2)?;
            Ok(BrowserEntry {
                name: label.to_string(),
                url: row.get(0)?,
                title: row.get(1).unwrap_or_default(),
                last_visit: chrome_time_to_iso(last_visit_time),
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for r in rows {
        if let Ok(e) = r {
            out.push(e);
        }
    }
    Ok(out)
}

fn chrome_time_to_iso(us: i64) -> Option<String> {
    // Chromium: microsegundos desde 1601-01-01 (WebKit epoch)
    let secs = us / 1_000_000 - 11_644_473_600;
    let dt = chrono_naive_from_secs(secs)?;
    Some(dt)
}

fn chrono_naive_from_secs(secs: i64) -> Option<String> {
    // Conversión manual sin dependencias de tiempo externas (UTC)
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    // Algoritmo civil (Howard Hinnant)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    if year < 1970 || year > 9999 {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02}"
    ))
}

fn firefox_history(path: &Path, label: &str) -> Result<Vec<BrowserEntry>, String> {
    // Recorre perfiles del directorio de Firefox
    let mut all = Vec::new();
    let mut profile_dirs = Vec::new();
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("places.sqlite").exists() {
                profile_dirs.push(p);
            }
        }
    }
    if profile_dirs.is_empty() {
        return Ok(all);
    }

    for dir in profile_dirs {
        let db = dir.join("places.sqlite");
        let copy = match snapshot_db(&db) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let conn = match open_read_only(&copy.path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let mut stmt = match conn.prepare(
            "SELECT url, title, visit_date
             FROM moz_places JOIN moz_historyvisits ON moz_places.id = moz_historyvisits.place_id
             WHERE visit_date > 0
             ORDER BY visit_date DESC LIMIT 200",
        ) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let rows = match stmt.query_map([], |row| {
            let visit_date: i64 = row.get(2)?;
            Ok(BrowserEntry {
                name: label.to_string(),
                url: row.get(0)?,
                title: row.get(1).unwrap_or_default(),
                last_visit: firefox_time_to_iso(visit_date),
            })
        }) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for r in rows.flatten() {
            if !all.iter().any(|e: &BrowserEntry| e.url == r.url) {
                all.push(r);
            }
        }
        if all.len() >= 200 {
            break;
        }
    }
    all.truncate(200);
    Ok(all)
}

fn firefox_time_to_iso(us: i64) -> Option<String> {
    // Firefox: microsegundos desde la época Unix
    chrono_naive_from_secs(us / 1_000_000)
}

fn safari_history(path: &Path, label: &str) -> Result<Vec<BrowserEntry>, String> {
    let copy = snapshot_db(path)?;
    let conn = open_read_only(&copy.path)?;

    let mut stmt = conn
        .prepare(
            "SELECT i.url, i.title, h.visit_time
             FROM history_visits h JOIN history_items i ON h.history_item = i.id
             ORDER BY h.visit_time DESC LIMIT 200",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let visit_time: i64 = row.get(2)?;
            Ok(BrowserEntry {
                name: label.to_string(),
                url: row.get(0)?,
                title: row.get(1).unwrap_or_default(),
                last_visit: safari_time_to_iso(visit_time),
            })
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for r in rows.flatten() {
        out.push(r);
    }
    Ok(out)
}

fn safari_time_to_iso(secs: i64) -> Option<String> {
    // Safari: segundos desde 2001-01-01
    chrono_naive_from_secs(secs + 978_307_200)
}

#[tauri::command]
pub fn browser_history(browser_id: String) -> Result<Vec<BrowserEntry>, String> {
    let _guard = HISTORY_LOCK.lock().map_err(|_| "Acceso simultáneo".to_string())?;
    let found = browsers();
    let info = found
        .iter()
        .find(|b| b.id == browser_id)
        .ok_or_else(|| "Navegador no encontrado".to_string())?;

    match info.id.as_str() {
        "chrome" | "edge" | "brave" | "opera" | "chromium" | "vivaldi" => {
            chromium_history(Path::new(&info.path), &info.label)
        }
        "firefox" => firefox_history(Path::new(&info.path), &info.label),
        "safari" => safari_history(Path::new(&info.path), &info.label),
        _ => Err("Navegador no soportado".into()),
    }
}

#[tauri::command]
pub fn delete_browser_history(browser_id: String) -> Result<(), String> {
    let _guard = HISTORY_LOCK.lock().map_err(|_| "Acceso simultáneo".to_string())?;
    let found = browsers();
    let info = found
        .iter()
        .find(|b| b.id == browser_id)
        .ok_or_else(|| "Navegador no encontrado".to_string())?;

    let mut targets = vec![PathBuf::from(&info.path)];
    if let Some(parent) = Path::new(&info.path).parent() {
        for suffix in ["-wal", "-shm", "-journal"] {
            let p = parent.join(format!("{}{}", file_stem(info.path.as_str()), suffix));
            if p.exists() {
                targets.push(p);
            }
        }
    }

    for t in &targets {
        match fs::remove_file(t) {
            Ok(()) => {}
            Err(e) => {
                return Err(format!(
                    "No se pudo eliminar el historial de {} ({}) — cierra el navegador y reintenta. Detalle: {e}",
                    info.label, t.display()
                ));
            }
        }
    }
    Ok(())
}

fn file_stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("History")
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_epoch_conversions() {
        assert_eq!(chrono_naive_from_secs(0).as_deref(), Some("1970-01-01 00:00:00"));
        assert_eq!(chrono_naive_from_secs(86_400).as_deref(), Some("1970-01-02 00:00:00"));
        // 2023-11-14 22:13:20 UTC
        assert_eq!(
            chrono_naive_from_secs(1_700_000_000).as_deref(),
            Some("2023-11-14 22:13:20")
        );
        // Bisiesto: 2024-02-29 12:00:00 UTC
        assert_eq!(
            chrono_naive_from_secs(1_709_208_000).as_deref(),
            Some("2024-02-29 12:00:00")
        );
        assert_eq!(chrono_naive_from_secs(-1), None);
    }

    #[test]
    fn chrome_time_conversion() {
        // WebKit epoch (1601): 13_186_760_008_000_000 µs = 2018-11-15 12:53:28 UTC
        let iso = chrome_time_to_iso(13_186_760_008_000_000);
        assert_eq!(iso.as_deref(), Some("2018-11-15 12:53:28"));
        // Un valor anterior a 1970 no debe convertir
        assert_eq!(chrome_time_to_iso(1_000), None);
    }

    #[test]
    fn firefox_and_safari_offsets() {
        // Firefox: µs Unix → 1.7e15 µs = 2023-11-14 22:13:20 UTC
        assert_eq!(
            firefox_time_to_iso(1_700_000_000_000_000),
            chrono_naive_from_secs(1_700_000_000)
        );
        // Safari: segundos desde 2001 → +978307200 equivale a epoch Unix
        assert_eq!(
            safari_time_to_iso(0),
            chrono_naive_from_secs(978_307_200)
        );
    }
}