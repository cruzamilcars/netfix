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

/// Motor de almacenamiento del historial: determina dónde vive el fichero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BrowserKind {
    /// Chromium: fichero `History` en `Default/` o en la raíz del perfil.
    Chromium,
    /// Firefox/Zen: directorio con perfiles que contienen `places.sqlite`.
    Firefox,
    /// Safari: fichero único `History.db`.
    Safari,
}

struct BrowserCandidate {
    id: &'static str,
    label: &'static str,
    /// Raíz del perfil (Chromium/Firefox) o fichero (Safari).
    path: String,
    kind: BrowserKind,
}

/// Tabla pura de candidatos por SO (sin tocar el FS: testeable).
/// `local` = %LOCALAPPDATA% (Win), `roaming` = %APPDATA% (Win), `home` = $HOME.
fn candidate_specs(os: &str, local: &str, roaming: &str, home: &str) -> Vec<BrowserCandidate> {
    let mut c: Vec<BrowserCandidate> = Vec::new();
    let mut add = |id: &'static str, label: &'static str, path: String, kind: BrowserKind| {
        c.push(BrowserCandidate { id, label, path, kind });
    };
    match os {
        "windows" => {
            add("chrome", "Google Chrome", format!("{local}\\Google\\Chrome\\User Data"), BrowserKind::Chromium);
            add("edge", "Microsoft Edge", format!("{local}\\Microsoft\\Edge\\User Data"), BrowserKind::Chromium);
            add("brave", "Brave", format!("{local}\\BraveSoftware\\Brave-Browser\\User Data"), BrowserKind::Chromium);
            // Opera vive en Roaming (%APPDATA%), no en Local: con la ruta
            // anterior nunca se detectaba en Windows.
            add("opera", "Opera", format!("{roaming}\\Opera Software\\Opera Stable"), BrowserKind::Chromium);
            add("opera_gx", "Opera GX", format!("{roaming}\\Opera Software\\Opera GX Stable"), BrowserKind::Chromium);
            add("chromium", "Chromium", format!("{local}\\Chromium\\User Data"), BrowserKind::Chromium);
            add("vivaldi", "Vivaldi", format!("{local}\\Vivaldi\\User Data"), BrowserKind::Chromium);
            // Arc es Chromium; si no se detecta, confirmar con arc://version
            // (en Windows la ruta exacta varía según el canal de instalación).
            add("arc", "Arc", format!("{local}\\Arc\\User Data"), BrowserKind::Chromium);
            // Ola 2025-2026 (navegador como agente IA): Dia es el sucesor de Arc
            // (The Browser Company); Comet (Perplexity) y Atlas (OpenAI) siguen
            // la convención Chromium. Si alguno no se detecta, confirmar su ruta
            // real en dia://version, comet://version o atlas://version.
            add("dia", "Dia", format!("{local}\\Dia\\User Data"), BrowserKind::Chromium);
            add("comet", "Comet", format!("{local}\\Comet\\User Data"), BrowserKind::Chromium);
            add("atlas", "Atlas", format!("{local}\\Atlas\\User Data"), BrowserKind::Chromium);
            // Opera Air convive con Opera/Opera GX en Roaming.
            add("opera_air", "Opera Air", format!("{roaming}\\Opera Software\\Opera Air Stable"), BrowserKind::Chromium);
            // Zen sigue el layout de Firefox (docs: %APPDATA%/zen/Profiles).
            add("zen", "Zen Browser", format!("{roaming}\\zen"), BrowserKind::Firefox);
        }
        "macos" => {
            add("chrome", "Google Chrome", format!("{home}/Library/Application Support/Google/Chrome"), BrowserKind::Chromium);
            add("safari", "Safari", format!("{home}/Library/Safari/History.db"), BrowserKind::Safari);
            add("firefox", "Firefox", format!("{home}/Library/Application Support/Firefox"), BrowserKind::Firefox);
            add("edge", "Microsoft Edge", format!("{home}/Library/Application Support/Microsoft Edge"), BrowserKind::Chromium);
            add("brave", "Brave", format!("{home}/Library/Application Support/BraveSoftware/Brave-Browser"), BrowserKind::Chromium);
            add("arc", "Arc", format!("{home}/Library/Application Support/Arc/User Data"), BrowserKind::Chromium);
            // Ola 2025-2026 (Dia/Comet/Atlas nacen Mac-first, layout Chromium).
            add("dia", "Dia", format!("{home}/Library/Application Support/Dia/User Data"), BrowserKind::Chromium);
            add("comet", "Comet", format!("{home}/Library/Application Support/Comet/User Data"), BrowserKind::Chromium);
            add("atlas", "Atlas", format!("{home}/Library/Application Support/Atlas/User Data"), BrowserKind::Chromium);
            add("zen", "Zen Browser", format!("{home}/Library/Application Support/zen"), BrowserKind::Firefox);
        }
        _ => {
            // Dia/Comet/Atlas/Arc/Opera Air no tienen build Linux (2026-12);
            // Zen sí (pre-XDG ~/.zen + XDG ≥1.18.6 ~/.config/zen).
            add("chrome", "Google Chrome", format!("{home}/.config/google-chrome"), BrowserKind::Chromium);
            add("chromium", "Chromium", format!("{home}/.config/chromium"), BrowserKind::Chromium);
            add("firefox", "Firefox", format!("{home}/.mozilla/firefox"), BrowserKind::Firefox);
            add("brave", "Brave", format!("{home}/.config/BraveSoftware/Brave-Browser"), BrowserKind::Chromium);
            add("edge", "Microsoft Edge", format!("{home}/.config/microsoft-edge"), BrowserKind::Chromium);
            // Zen pre-XDG (~/.zen) y XDG (≥1.18.6: ~/.config/zen); gana la primera existente.
            add("zen", "Zen Browser", format!("{home}/.zen"), BrowserKind::Firefox);
            add("zen", "Zen Browser", format!("{home}/.config/zen"), BrowserKind::Firefox);
        }
    }
    c
}

/// Localiza el fichero `History` de un perfil Chromium: la mayoría usa
/// `Default/History`, pero Opera/Opera GX lo guardan en la raíz del perfil.
fn resolve_chromium_history(root: &Path) -> Option<PathBuf> {
    let def = root.join("Default").join("History");
    if def.is_file() {
        return Some(def);
    }
    let flat = root.join("History");
    if flat.is_file() {
        return Some(flat);
    }
    None
}

fn browsers() -> Vec<BrowserInfo> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming = std::env::var("APPDATA").unwrap_or_default();
    let home = dirs_home();
    let mut out = Vec::new();

    for c in candidate_specs(std::env::consts::OS, &local, &roaming, &home) {
        // Gana la primera raíz existente por id (p. ej. Zen: ~/.zen antes que ~/.config/zen).
        if out.iter().any(|b: &BrowserInfo| b.id == c.id) {
            continue;
        }
        match c.kind {
            BrowserKind::Chromium => {
                if let Some(file) = resolve_chromium_history(Path::new(&c.path)) {
                    out.push(BrowserInfo {
                        id: c.id.into(),
                        label: c.label.into(),
                        path: file.display().to_string(),
                    });
                }
            }
            BrowserKind::Firefox => {
                if Path::new(&c.path).is_dir() {
                    out.push(BrowserInfo { id: c.id.into(), label: c.label.into(), path: c.path });
                }
            }
            BrowserKind::Safari => {
                if Path::new(&c.path).exists() {
                    out.push(BrowserInfo { id: c.id.into(), label: c.label.into(), path: c.path });
                }
            }
        }
    }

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

/// Lee el `History` de Chromium desde una copia temporal (fichero resuelto
/// por [`resolve_chromium_history`]: `Default/History` u `History` en raíz).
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

/// Busca directorios de perfil con `places.sqlite` hasta 2 niveles bajo la
/// raíz (Firefox: `<raíz>/<perfil>/`; Zen: `<raíz>/<perfil>/` o
/// `<raíz>/Profiles/<perfil>/`). Ordenado para resultados deterministas.
fn collect_places_dirs(root: &Path, out: &mut Vec<PathBuf>) {
    let mut level1: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                level1.push(p);
            }
        }
    }
    level1.sort();
    for dir in &level1 {
        if dir.join("places.sqlite").is_file() {
            out.push(dir.clone());
        } else if let Ok(entries) = fs::read_dir(dir) {
            let mut level2: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.join("places.sqlite").is_file())
                .collect();
            level2.sort();
            out.extend(level2);
        }
        if out.len() >= 20 {
            break;
        }
    }
}

fn firefox_history(path: &Path, label: &str) -> Result<Vec<BrowserEntry>, String> {
    // Recorre perfiles del directorio (Firefox, Zen y derivados)
    let mut all = Vec::new();
    let mut profile_dirs = Vec::new();
    collect_places_dirs(path, &mut profile_dirs);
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
        "chrome" | "edge" | "brave" | "opera" | "opera_gx" | "opera_air" | "arc" | "dia"
        | "comet" | "atlas" | "chromium" | "vivaldi" => {
            chromium_history(Path::new(&info.path), &info.label)
        }
        "firefox" | "zen" => firefox_history(Path::new(&info.path), &info.label),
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
    // Los sidecars (-wal/-shm/-journal) viven junto al fichero: se usa el
    // nombre completo (antes `file_stem` rompía los de Safari: `History.db-wal`).
    let file_name = Path::new(&info.path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("History");
    if let Some(parent) = Path::new(&info.path).parent() {
        for suffix in ["-wal", "-shm", "-journal"] {
            let p = parent.join(format!("{}{}", file_name, suffix));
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

    fn spec_path<'a>(specs: &'a [BrowserCandidate], id: &str) -> Option<&'a str> {
        specs.iter().find(|c| c.id == id).map(|c| c.path.as_str())
    }

    #[test]
    fn specs_windows_opera_en_roaming_y_nuevos() {
        let specs = candidate_specs("windows", "C:\\L", "C:\\R", "C:\\H");
        // Bug corregido: Opera vive en Roaming, nunca en Local.
        let opera = spec_path(&specs, "opera").unwrap();
        assert!(opera.starts_with("C:\\R\\Opera Software\\Opera Stable"), "{opera}");
        assert!(!opera.starts_with("C:\\L"), "Opera no vive en LocalAppData: {opera}");
        assert!(spec_path(&specs, "opera_gx").unwrap().contains("Opera GX Stable"));
        assert!(spec_path(&specs, "arc").is_some());
        assert!(spec_path(&specs, "zen").is_some());
        assert!(spec_path(&specs, "chrome").unwrap().contains("Chrome"));
    }

    #[test]
    fn specs_macos_arc_y_zen_sin_gx() {
        let specs = candidate_specs("macos", "", "", "/Users/ana");
        assert_eq!(
            spec_path(&specs, "arc").unwrap(),
            "/Users/ana/Library/Application Support/Arc/User Data"
        );
        assert!(spec_path(&specs, "zen").unwrap().contains("/zen"));
        assert!(spec_path(&specs, "opera_gx").is_none(), "GX es Windows-first");
        assert!(spec_path(&specs, "opera_air").is_none(), "Air es Windows-first");
    }

    #[test]
    fn specs_linux_zen_xdg_fallback_y_sin_arc() {
        let specs = candidate_specs("linux", "", "", "/home/ana");
        let paths: Vec<&str> = specs.iter().filter(|c| c.id == "zen").map(|c| c.path.as_str()).collect();
        assert_eq!(paths.len(), 2, "Zen: ~/.zen + fallback XDG ~/.config/zen");
        assert!(paths[0].ends_with("/.zen"), "{}", paths[0]);
        assert!(paths[1].ends_with("/.config/zen"), "{}", paths[1]);
        assert!(specs.iter().all(|c| c.id != "arc"), "Arc no tiene build Linux");
    }

    #[test]
    fn specs_windows_ola_ia_2026_dia_comet_atlas_air() {
        let specs = candidate_specs("windows", "C:\\L", "C:\\R", "C:\\H");
        // Dia (sucesor de Arc), Comet (Perplexity) y Atlas (OpenAI): layout Chromium.
        let dia = spec_path(&specs, "dia").unwrap();
        assert!(dia.ends_with("Dia\\User Data"), "{dia}");
        assert!(spec_path(&specs, "comet").unwrap().contains("Comet"));
        assert!(spec_path(&specs, "atlas").unwrap().contains("Atlas"));
        // Opera Air convive con Opera/Opera GX en Roaming.
        let air = spec_path(&specs, "opera_air").unwrap();
        assert!(air.starts_with("C:\\R\\Opera Software\\Opera Air Stable"), "{air}");
        assert!(!air.starts_with("C:\\L"), "Air no vive en LocalAppData: {air}");
    }

    #[test]
    fn specs_macos_dia_comet_atlas() {
        let specs = candidate_specs("macos", "", "", "/Users/ana");
        assert_eq!(
            spec_path(&specs, "dia").unwrap(),
            "/Users/ana/Library/Application Support/Dia/User Data"
        );
        assert!(spec_path(&specs, "comet").unwrap().contains("/Comet/User Data"));
        assert!(spec_path(&specs, "atlas").unwrap().contains("/Atlas/User Data"));
    }

    #[test]
    fn specs_linux_sin_ola_ia_2026() {
        let specs = candidate_specs("linux", "", "", "/home/ana");
        for id in ["dia", "comet", "atlas", "opera_air"] {
            assert!(spec_path(&specs, id).is_none(), "{id} no tiene build Linux");
        }
    }

    fn unique_tmp(suffix: &str) -> PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("netfix_t_{nanos}_{suffix}"))
    }

    #[test]
    fn chromium_history_prefiere_default_y_acepta_raiz() {
        let root = unique_tmp("chromium");
        let def = root.join("Default");
        fs::create_dir_all(&def).unwrap();
        fs::write(root.join("History"), b"x").unwrap();
        fs::write(def.join("History"), b"x").unwrap();
        // Opera/Opera GX guardan History en la raíz; el resto en Default/.
        assert_eq!(resolve_chromium_history(&root).unwrap(), def.join("History"));
        fs::remove_file(def.join("History")).unwrap();
        assert_eq!(resolve_chromium_history(&root).unwrap(), root.join("History"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn chromium_history_sin_fichero() {
        let root = unique_tmp("empty");
        fs::create_dir_all(&root).unwrap();
        assert!(resolve_chromium_history(&root).is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn firefox_encuentra_places_a_dos_niveles() {
        // Layout Zen Windows: <raíz>/Profiles/<perfil>/places.sqlite
        let root = unique_tmp("zen");
        let prof = root.join("Profiles").join("abc123.default");
        fs::create_dir_all(&prof).unwrap();
        let db = prof.join("places.sqlite");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT);
             CREATE TABLE moz_historyvisits (id INTEGER PRIMARY KEY, place_id INTEGER, visit_date INTEGER);
             INSERT INTO moz_places VALUES (1,'https://ejemplo.test/','Ejemplo');
             INSERT INTO moz_historyvisits VALUES (1,1,1700000000000000);",
        )
        .unwrap();
        drop(conn);
        let got = firefox_history(&root, "Zen").unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].url, "https://ejemplo.test/");
        assert_eq!(got[0].last_visit.as_deref(), Some("2023-11-14 22:13:20"));
        fs::remove_dir_all(&root).unwrap();
    }
}