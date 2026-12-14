//! Utilidades de administración y comprobación de actualizaciones.

use serde::Serialize;
use tauri::AppHandle;

use crate::i18n::tr;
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
        log(&app, "info", tr("NetFix se reiniciará con permisos de administrador…", "NetFix will restart with administrator permissions…"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::process::exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(tr("El relanzamiento elevado solo está disponible en Windows.", "Elevated relaunch is only available on Windows.").into())
    }
}

#[derive(Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
    /// La version instalada es MAS NUEVA que la ultima release publicada
    /// (build de desarrollo; CI deshabilitado o release sin publicar).
    #[serde(default)]
    pub dev_build_ahead: bool,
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

const OFFLINE_HINT: &str = " Las herramientas de reparación locales (Renovar IP, Limpiar DNS, Reseteo Profundo) siguen disponibles sin internet.";
const OFFLINE_HINT_EN: &str = " Local repair tools (Renew IP, Flush DNS, Deep Reset) are still available offline.";

fn offline_err(msg_es: &str, msg_en: &str) -> String {
    let hint_es = OFFLINE_HINT;
    let hint_en = OFFLINE_HINT_EN;
    if crate::i18n::is_en() {
        format!("{}{}", msg_en, hint_en)
    } else {
        format!("{}{}", msg_es, hint_es)
    }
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
        return Err(offline_err("Sin conexión a internet — no se pudo consultar GitHub Releases.", "No internet connection — could not check GitHub Releases."));
    }
    if let Ok(c) = code {
        if c != 0 {
            let content = read_output_file(&out);
            // curl exit 6 = couldn't resolve host, 7 = connect failed, 28 = timeout => offline
            if content.is_empty() {
                return Err(offline_err(&format!("Sin conexión a internet — GitHub no respondió (código {c})."), &format!("No internet connection — GitHub did not respond (code {c}).")));
            }
            // Si hay contenido pero no es JSON válido, también puede ser portal cautivo/offline
            if !content.trim_start().starts_with('{') {
                return Err(offline_err("Sin conexión a internet o respuesta inválida de GitHub.", "No internet connection or invalid GitHub response."));
            }
            // Re-crea out para el parseo posterior
            let _ = std::fs::write(&out, &content);
        }
    }
    let content = read_output_file(&out);
    if content.trim().is_empty() {
        return Err(offline_err("Sin conexión a internet — GitHub devolvió una respuesta vacía.", "No internet connection — GitHub returned an empty response."));
    }
    let v: serde_json::Value =
        serde_json::from_str(&content).map_err(|_| offline_err("Sin conexión a internet o respuesta inválida de GitHub.", "No internet connection or invalid GitHub response."))?;
    let latest = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or_else(|| offline_err("La respuesta de GitHub no incluye tag_name.", "GitHub response does not include tag_name."))?
        .to_string();
    let url = v
        .get("html_url")
        .and_then(|t| t.as_str())
        .unwrap_or("https://github.com/cruzamilcars/netfix/releases/latest")
        .to_string();
    // Tres estados, no dos: "hay update", "al dia" y el que confundia -
    // build de desarrollo MAS NUEVA que la ultima release publicada
    // (ocurre cuando CI esta deshabilitado y las versiones solo existen
    // en el codigo). Sin el flag, el updater decia "ya tienes la ultima"
    // aunque la release publicada fuera mas vieja que el codigo instalado.
    Ok(UpdateInfo {
        update_available: is_newer(&latest, &current),
        dev_build_ahead: !is_newer(&latest, &current) && current != latest,
        latest,
        current,
        url,
    })
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Elige el asset correcto de una release según la plataforma.
/// Windows prefiere el instalador NSIS; Linux, el AppImage portátil.
fn pick_asset<'a>(names: Vec<&'a str>, os: &str) -> Option<String> {
    let wanted: &[&str] = match os {
        "windows" => &["x64-setup.exe"],
        "linux" => &["AppImage"],
        _ => return None,
    };
    for marker in wanted {
        for n in &names {
            if n.contains(marker) {
                return Some((*n).to_string());
            }
        }
    }
    None
}

fn downloads_dir() -> Result<std::path::PathBuf, String> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map_err(|_| tr("No se pudo determinar la carpeta del usuario", "Could not determine user folder").to_string())?;
    let dl = std::path::PathBuf::from(&home).join("Downloads");
    Ok(if dl.exists() { dl } else { PathBuf::from(home) })
}

use std::path::PathBuf;

/// Consulta la última release, elige el binario para esta plataforma,
/// lo descarga a Descargas y devuelve la ruta completa.
#[tauri::command]
pub fn download_latest_release(app: AppHandle) -> Result<String, String> {
    let os_key = match crate::net_ops::RunningOs::detect() {
        crate::net_ops::RunningOs::Windows => "windows",
        crate::net_ops::RunningOs::Linux => "linux",
        crate::net_ops::        RunningOs::Macos => {
            return Err(
                tr("macOS aún no tiene builds publicados. Sigue el repo para enterarte del primero.",
                   "macOS does not have published builds yet. Follow the repo to know when the first one drops.").into(),
            );
        }
        crate::net_ops::RunningOs::Other => return Err(tr("Plataforma no soportada.", "Unsupported platform.").into()),
    };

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
    )
    .map_err(|_| offline_err("Sin conexión a internet — no se pudo consultar GitHub Releases.", "No internet connection — could not check GitHub Releases."))?;
    if code != 0 {
        return Err(offline_err(&format!("Sin conexión a internet — GitHub respondió con código {code}."), &format!("No internet connection — GitHub responded with code {code}.")));
    }
    let content = read_output_file(&out);
    let v: serde_json::Value =
        serde_json::from_str(&content).map_err(|_| tr("Respuesta inválida de GitHub.", "Invalid GitHub response.").to_string())?;

    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .unwrap_or("?")
        .to_string();
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| tr("La respuesta no incluye assets.", "Response does not include assets.").to_string())?;
    let names: Vec<&str> = assets
        .iter()
        .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
        .collect();
    let chosen = pick_asset(names.clone(), os_key)
        .ok_or_else(|| format!("{}", tr(&format!("No hay un binario para {os_key} en la release {tag}"), &format!("No binary for {os_key} in release {tag}"))))?;
    let url = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(chosen.as_str()))
        .and_then(|a| a.get("browser_download_url").and_then(|u| u.as_str()))
        .ok_or_else(|| tr("No se encontró la URL de descarga.", "Download URL not found.").to_string())?
        .to_string();

    let dest = downloads_dir()?.join(&chosen);
    log(&app, "info", format!("{} {chosen}…", tr("Descargando", "Downloading")));

    let parts: Vec<String> = vec![
        "curl".into(),
        "-L".into(),
        "-m".into(),
        "600".into(),
        "--retry".into(),
        "2".into(),
        "-o".into(),
        dest.display().to_string(),
        url,
    ];
    let log_file = temp_path("netfix_dl", "log");
    let mut child = spawn_capture(&parts, &log_file)
        .map_err(|e| format!("{}: {e}", tr("No se pudo iniciar curl", "Could not start curl")))?;
    let dl_code = crate::net_ops::wait_with_timeout(&mut child, 600)
        .ok_or_else(|| tr("La descarga agotó el tiempo límite (10 min).", "Download timed out (10 min).").to_string())?;
    let _ = read_output_file(&log_file);
    if dl_code != 0 {
        let _ = std::fs::remove_file(&dest);
        return Err(format!("{} (código {dl_code})", tr("La descarga falló", "Download failed")));
    }
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        let _ = std::fs::remove_file(&dest);
        return Err(offline_err("El archivo descargado está vacío — verifica tu conexión a internet.", "The downloaded file is empty — check your internet connection."));
    }

    let shown = dest.display().to_string();
    log(&app, "success", format!("{}: {shown}", tr("Descargado", "Downloaded")));
    #[cfg(windows)]
    {
        // Abre el Explorador con el archivo seleccionado (el código es 1 aunque salga bien)
        let sel = temp_path("netfix_open", "log");
        let _ = run_capture_silent(&["explorer", &format!("/select,{}", shown)], &sel);
    }
    Ok(shown)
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

    #[test]
    fn asset_selection() {
        let names = [
            "NetFix_0.5.0_amd64.AppImage",
            "NetFix_0.5.0_amd64.deb",
            "NetFix_0.5.0_x64-setup.exe",
            "NetFix_0.5.0_x64_en-US.msi",
            "netfix.exe",
        ];
        assert_eq!(
            pick_asset(names.to_vec(), "windows").as_deref(),
            Some("NetFix_0.5.0_x64-setup.exe")
        );
        assert_eq!(
            pick_asset(names.to_vec(), "linux").as_deref(),
            Some("NetFix_0.5.0_amd64.AppImage")
        );
        assert_eq!(pick_asset(names.to_vec(), "macos"), None);
    }
}