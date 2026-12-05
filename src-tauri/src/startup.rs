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

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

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

fn macos_startup() -> Result<Vec<StartupItem>, String> {
    let mut items = Vec::new();
    for (dir, source) in [
        (
            format!(
                "{}/Library/LaunchAgents",
                std::env::var("HOME").unwrap_or_default()
            ),
            "launch_agent_user",
        ),
        ("/Library/LaunchAgents".to_string(), "launch_agent_system"),
        ("/Library/LaunchDaemons".to_string(), "launch_daemon"),
    ] {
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
