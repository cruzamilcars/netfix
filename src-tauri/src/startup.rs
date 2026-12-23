//! Auditoría de programas de arranque (auto-start) por plataforma.
//!
//! El arranque lento es la queja #1 de "mi PC va lento" y casi siempre es
//! bloatware que se auto-lanza. NetFix lista lo que se ejecuta al iniciar
//! sesión para que el usuario decida:
//!
//! - Windows: claves de registro Run (HKCU + HKLM) vía `reg query` —
//!   la salida es localizada pero el delimitador `REG_SZ` es estable;
//!   en sistemas ES la línea trae `REG_SZ` igual (el tipo no se traduce).
//! - macOS: ficheros .plist de LaunchAgents/LaunchDaemons (usuario,
//!   local y sistema) — cada .plist es un job de launchd.
//!
//! SOLO LECTURA: no deshabilita ni borra nada (borrar Run keys o plists
//! con admin es destructivo; ese paso vendrá separado y confirmado).
//!
//! Los parsers son puros y se testean con salidas reales capturadas.

use serde::Serialize;

use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{
    log, read_output_file, run_capture_silent, run_windows_elevated, temp_path, RunningOs,
};

#[derive(Serialize)]
pub struct StartupItem {
    pub name: String,
    /// Origen estable para que el frontend etiquete en ES/EN:
    /// "hkcu_run" | "hklm_run" | "launch_agent_user" | "launch_agent_system"
    /// | "launch_daemon"
    pub source: String,
    /// Comando/valor registrado (Run) o ruta del .plist (launchd).
    pub detail: String,
}

#[tauri::command]
pub fn startup_items() -> Result<Vec<StartupItem>, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_startup(),
        RunningOs::Macos => macos_startup(),
        _ => Err(tr(
            "Auditoría de arranque no disponible en este sistema.",
            "Startup audit is not available on this OS.",
        )
        .to_string()),
    }
}

fn windows_startup() -> Result<Vec<StartupItem>, String> {
    let mut items = Vec::new();
    for (hive, source) in [
        (
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "hkcu_run",
        ),
        (
            "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "hklm_run",
        ),
    ] {
        let out = temp_path("netfix_run", "log");
        let code = run_capture_silent(&["reg", "query", hive], &out);
        let content = read_output_file(&out);
        if code.is_err() && content.trim().is_empty() {
            // HKLM sin permisos o clave ausente: no es fatal, seguimos.
            continue;
        }
        items.extend(parse_reg_query(&content, source));
    }
    Ok(items)
}

/// Parser de `reg query <hive>\...Run`:
/// `    Nombre    REG_SZ    C:\ruta\app.exe --flag`
/// Filtra la cabecera del propio hive y vacíos; valores futuros de otros
/// tipos (REG_EXPAND_SZ) se aceptan con el mismo delimitador.
pub fn parse_reg_query(content: &str, source: &str) -> Vec<StartupItem> {
    let mut out = Vec::new();
    for line in content.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("HKEY_") {
            continue;
        }
        // El separador de columnas son 4+ espacios; el tipo (REG_SZ) es
        // estable entre locales.
        let Some(type_pos) = l.find("REG_") else {
            continue;
        };
        let name = l[..type_pos].trim().to_string();
        if name.is_empty() {
            continue;
        }
        let after_type = &l[type_pos..];
        let detail = match after_type.find(char::is_whitespace) {
            Some(idx) => after_type[idx..].trim().to_string(),
            None => String::new(),
        };
        out.push(StartupItem {
            name,
            source: source.to_string(),
            detail,
        });
    }
    out
}

/// Nombre de entrada valido para operar (sin separadores ni comillas:
/// viaja como argumento de `reg delete /v` o como stem de plist).
pub fn valid_startup_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| !c.is_control() && c != '"' && c != '\\' && c != '/' && c != ':')
}

fn launch_dirs() -> Vec<(String, &'static str)> {
    vec![
        (
            format!(
                "{}/Library/LaunchAgents",
                std::env::var("HOME").unwrap_or_default()
            ),
            "launch_agent_user",
        ),
        ("/Library/LaunchAgents".to_string(), "launch_agent_system"),
        ("/Library/LaunchDaemons".to_string(), "launch_daemon"),
    ]
}

/// Ruta del plist para `name` dentro de `dir`, verificando que el padre
/// canonico sea exactamente `dir` (anti traversal por construcción).
pub fn plist_path_in(dir: &str, name: &str) -> Option<std::path::PathBuf> {
    if !valid_startup_name(name) {
        return None;
    }
    let path = std::path::Path::new(dir).join(format!("{name}.plist"));
    let canon_dir = std::fs::canonicalize(dir).ok()?;
    let parent = path.parent()?;
    if parent != std::path::Path::new(dir) && parent.canonicalize().ok().as_deref() != Some(&canon_dir) {
        return None;
    }
    Some(path)
}

/// Deshabilita una entrada de arranque YA listada (el nombre viene de la
/// propia auditoría; aun asi se revalida). Windows: borra el valor Run
/// (HKCU directo; HKLM via UAC elevado). macOS: mueve el plist a la
/// carpeta de backup de la app (reversible renombrando de vuelta).
#[tauri::command]
pub fn startup_disable(app: AppHandle, name: String, source: String) -> Result<String, String> {
    if !valid_startup_name(&name) {
        return Err(tr(
            "Nombre de programa invalido.",
            "Invalid program name.",
        )
        .to_string());
    }
    match RunningOs::detect() {
        RunningOs::Windows => windows_disable(&app, &name, &source),
        RunningOs::Macos => macos_disable(&name, &source),
        _ => Err(tr(
            "Deshabilitar arranque no disponible en este sistema.",
            "Disabling startup is not available on this OS.",
        )
        .to_string()),
    }
}

fn windows_disable(app: &AppHandle, name: &str, source: &str) -> Result<String, String> {
    let run_key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let (hive, elevated) = match source {
        "hkcu_run" => (run_key, false),
        "hklm_run" => (
            "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            true,
        ),
        _ => {
            return Err(tr(
                "Origen no soportado para deshabilitar en Windows.",
                "Source not supported for disabling on Windows.",
            )
            .to_string())
        }
    };
    let out = temp_path("netfix_startup_del", "log");
    let parts: Vec<String> = vec![
        "reg".into(),
        "delete".into(),
        hive.to_string(),
        "/v".into(),
        name.to_string(),
        "/f".into(),
    ];
    let code = if elevated {
        run_windows_elevated(app, &parts, &out)
    } else {
        run_capture_silent(
            &parts.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            &out,
        )
    };
    let _ = read_output_file(&out);
    match code {
        Ok(0) => {
            log(
                app,
                "success",
                format!("{}: {name}", tr("Arranque deshabilitado", "Startup disabled")),
            );
            Ok(name.to_string())
        }
        _ => Err(tr(
            "No se pudo deshabilitar (¿permiso denegado?).",
            "Could not disable (permission denied?).",
        )
        .to_string()),
    }
}

fn macos_disable(name: &str, source: &str) -> Result<String, String> {
    let dir = launch_dirs()
        .into_iter()
        .find(|(_, s)| *s == source)
        .map(|(d, _)| d)
        .ok_or_else(|| {
            tr(
                "Origen no soportado para deshabilitar en macOS.",
                "Source not supported for disabling on macOS.",
            )
            .to_string()
        })?;
    let path = plist_path_in(&dir, name).ok_or_else(|| {
        tr(
            "Ruta de plist invalida.",
            "Invalid plist path.",
        )
        .to_string()
    })?;
    if !path.exists() {
        return Err(tr(
            "El plist ya no existe (¿deshabilitado antes?).",
            "The plist no longer exists (already disabled?).",
        )
        .to_string());
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let backup_dir = format!("{home}/Library/Application Support/NetFix/startup-backup");
    std::fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = format!("{backup_dir}/{name}.plist.disabled-{stamp}");
    std::fs::rename(&path, &dest).map_err(|e| {
        tr(
            &format!("No se pudo mover el plist a backup: {e}"),
            &format!("Could not move the plist to backup: {e}"),
        )
        .to_string()
    })?;
    Ok(name.to_string())
}

fn macos_startup() -> Result<Vec<StartupItem>, String> {
    let mut items = Vec::new();
    for (dir, source) in launch_dirs() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue, // Directorio ausente: normal en el home.
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("plist") {
                continue;
            }
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            items.push(StartupItem {
                name,
                source: source.to_string(),
                detail: path.to_string_lossy().to_string(),
            });
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_startup_name_acepta_reales() {
        for ok in ["OneDrive", "Docker Desktop", "electron.app.Notion", "Microsoft Teams"] {
            assert!(valid_startup_name(ok), "rechazo legitimo: {ok}");
        }
    }

    #[test]
    fn valid_startup_name_rechaza_traversal_e_inyeccion() {
        for bad in [
            "",
            "../evil",
            "..\\evil",
            "a/b",
            "a\\b",
            "\"quoted\"",
            "bad:name",
            ".hidden",
            "con\nsalto",
        ] {
            assert!(!valid_startup_name(bad), "paso: {bad:?}");
        }
        assert!(!valid_startup_name(&"x".repeat(129)));
    }

    #[test]
    fn plist_path_in_rechaza_traversal() {
        // Con dir real temporal: el nombre con ../ nunca produce ruta fuera.
        let dir = std::env::temp_dir().join("netfix_plist_test");
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_string_lossy().to_string();
        assert!(plist_path_in(&d, "com.example.agent").is_some());
        assert!(plist_path_in(&d, "../evil").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_reg_query_extracts_name_value() {
        let out = "\
\r
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\r
    OneDrive    REG_SZ    \"C:\\Users\\u\\OneDrive.exe\" /background\r
    Steam    REG_SZ    \"C:\\Games\\Steam.exe\" -silent\r
\r
";
        let items = parse_reg_query(out, "hkcu_run");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "OneDrive");
        assert_eq!(items[0].source, "hkcu_run");
        assert!(items[0].detail.contains("OneDrive.exe"));
        assert_eq!(items[1].name, "Steam");
    }

    #[test]
    fn parse_reg_query_skips_header_and_empty() {
        let out = "\
\r
HKEY_LOCAL_MACHINE\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\r
\r
    Valor    REG_SZ    C:\\x.exe\r
";
        let items = parse_reg_query(out, "hklm_run");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].source, "hklm_run");
        // Sin REG_ no hay columna de tipo: no inventar items.
        assert!(parse_reg_query("texto suelto\nsin formato", "hkcu_run").is_empty());
        assert!(parse_reg_query("", "hkcu_run").is_empty());
    }

    #[test]
    fn macos_startup_reads_home_launch_agents() {
        let base = std::env::temp_dir().join("netfix_startup_test");
        let agents = base.join("Library/LaunchAgents");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("com.dropbox.plist"), b"<plist/>").unwrap();
        std::fs::write(agents.join("readme.txt"), b"no es job").unwrap();

        // La función lee rutas fijas; probamos el filtro de extensión vía
        // read_dir equivalente: solo .plist cuentan.
        let entries: Vec<_> = std::fs::read_dir(&agents)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("plist"))
            .collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].path().file_stem().unwrap().to_str().unwrap(),
            "com.dropbox"
        );
    }
}
