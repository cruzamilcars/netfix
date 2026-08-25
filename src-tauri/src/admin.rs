//! Utilidades de administración y comprobación de actualizaciones.

use serde::Serialize;
use tauri::AppHandle;

use crate::net_ops::{log, spawn_capture, read_output_file, run_capture_silent, temp_path};

/// ¿El proceso actual tiene privilegios de administrador/root?
#[tauri::command]
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        let out = temp_path("netfix_admin", "log");
        run_capture_silent(&["fltmc"], &out).map(|c| c == 0).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let out = temp_path("netfix_admin", "log");
        if run_capture_silent(&["id", "-u"], &out).is_ok() {
            read_output_file(&out).trim() == "0"
        } else {
            false
        }
    }
}

/// Relanza la app elevada (Windows: UAC). La instancia actual sale tras el
/// spawn para no chocar con el plugin de instancia única.
#[tauri::command]
pub fn relaunch_as_admin(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let script = format!(
            "$ErrorActionPreference = 'Stop'\r\n\
             Start-Sleep -Milliseconds 800\r\n\
             try {{\r\n\
             \x20 Start-Process -FilePath '{}' -Verb RunAs | Out-Null\r\n\
             \x20 exit 0\r\n\
             }} catch {{\r\n\
             \x20 exit 1\r\n\
             }}\r\n",
            exe.display()
        );
        let ps = temp_path("netfix_relaunch", "ps1");
        let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
        for unit in script.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;
        let out = temp_path("netfix_relaunch_out", "log");
        let child = spawn_capture(
            &[
                "powershell".into(),
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-ExecutionPolicy".into(),
                "Bypass".into(),
                "-File".into(),
                ps.display().to_string(),
            ],
            &out,
        )
        .map_err(|e| e.to_string())?;
        // El script PS espera 800 ms antes de lanzar la nueva instancia:
        // salimos antes para liberar el lock de instancia única.
        drop(child);
        log(&app, "info", "NetFix se reiniciará con permisos de administrador…");
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::process::exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("El relanzamiento elevado solo está disponible en Windows.".into())
    }
}

#[derive(Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    pub url: String,
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.trim().parse().unwrap_or(0))
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let l = parse_version(latest);
    let c = parse_version(current);
    for i in 0..3 {
        let lv = l.get(i).copied().unwrap_or(0);
        let cv = c.get(i).copied().unwrap_or(0);
        if lv != cv {
            return lv > cv;
        }
    }
    false
}

/// Comprueba la última release en GitHub. Solo se ejecuta cuando el usuario
/// lo pide (mantiene el compromiso de no hacer llamadas de red por su cuenta).
#[tauri::command]
pub fn check_updates() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let out = temp_path("netfix_upd", "log");
    let code = run_capture_silent(
        &[
            "curl",
            "-s",
            "-m",
            "15",
            "-H",
            "User-Agent: netfix-app",
            "-H",
            "Accept: application/vnd.github+json",
            "https://api.github.com/repos/cruzamilcars/netfix/releases/latest",
        ],
        &out,
    );
    if code.is_err() {
        return Err("No se pudo consultar GitHub Releases (¿sin conexión?).".into());
    }
    let content = read_output_file(&out);
    let v: serde_json::Value =
        serde_json::from_str(&content).map_err(|_| "Respuesta inválida de GitHub.".to_string())?;
    let latest = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or_else(|| "La respuesta no incluye tag_name.".to_string())?
        .to_string();
    let url = v
        .get("html_url")
        .and_then(|t| t.as_str())
        .unwrap_or("https://github.com/cruzamilcars/netfix/releases/latest")
        .to_string();
    Ok(UpdateInfo {
        update_available: is_newer(&latest, &current),
        latest,
        current,
        url,
    })
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparisons() {
        assert!(is_newer("v0.4.0", "0.3.0"));
        assert!(is_newer("0.3.10", "0.3.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.9", "0.3.0"));
        assert!(!is_newer("0.3.0", "0.3.0-beta"));
    }

    #[test]
    fn version_parsing_tolerant() {
        assert_eq!(parse_version("v1.2.3"), vec![1, 2, 3]);
        assert_eq!(parse_version("0.4"), vec![0, 4]);
    }
}