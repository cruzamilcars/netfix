//! Utilidades de administración y comprobación de actualizaciones.

use serde::Serialize;
use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, ps_quote, spawn_capture, read_output_file, run_capture_silent, temp_path};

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
             \x20 Start-Process -FilePath {} -Verb RunAs | Out-Null\r\n\
             \x20 exit 0\r\n\
             }} catch {{\r\n\
             \x20 exit 1\r\n\
             }}\r\n",
            ps_quote(&exe.display().to_string())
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

/// Canal de descarga admitido (CWE-494: actualización sin verificar).
///
/// `curl -L` sigue cualquier esquema y host que el servidor (o una red
/// hostil) devuelva: `http://` degrada a claro, `file://` leería un archivo
/// local y un host ajeno rompe la cadena de confianza hacia GitHub. Solo
/// HTTPS hacia los dominios reales de entrega de assets.
fn is_allowed_asset_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    // `github.com@evil.example` no debe pasar por contener el dominio bueno.
    if host.contains('@') || host.contains('\\') {
        return false;
    }
    host == "github.com"
        || host == "objects.githubusercontent.com"
        || host == "release-assets.githubusercontent.com"
        || host.ends_with(".githubusercontent.com")
}

/// Extrae el `digest` ("sha256:HEX") del asset elegido en el JSON de la
/// release. GitHub lo expone para los assets nuevos; los viejos no lo traen
/// (None = sin verificacion, camino de siempre con magic bytes).
fn extract_digest(asset: &serde_json::Value) -> Option<String> {
    asset
        .get("digest")
        .and_then(|d| d.as_str())
        .filter(|d| d.starts_with("sha256:"))
        .map(|d| d["sha256:".len()..].to_uppercase())
        .filter(|d| !d.is_empty())
}

/// Hash SHA256 del archivo via herramienta del sistema (sin dependencias):
/// Get-FileHash en Windows, sha256sum en Linux/macOS.
fn compute_file_hash(path: &std::path::Path) -> Result<String, String> {
    let os = crate::net_ops::RunningOs::detect();
    let out = crate::net_ops::temp_path("netfix_hash", "log");
    let parts: Vec<String> = match os {
        crate::net_ops::RunningOs::Windows => vec![
            "powershell".into(),
            "-NoProfile".into(),
            "-Command".into(),
            format!(
                "(Get-FileHash -Algorithm SHA256 -LiteralPath '{}').Hash",
                path.display()
            ),
        ],
        _ => vec!["sha256sum".into(), path.display().to_string()],
    };
    let log_file = crate::net_ops::temp_path("netfix_hash_out", "log");
    let child = crate::net_ops::spawn_capture(&parts, &log_file)
        .map_err(|e| format!("No se pudo calcular el SHA256: {e}"))?;
    let code = crate::net_ops::finish_capture(child)?;
    let output = crate::net_ops::read_output_file(&log_file);
    if code != 0 {
        return Err(format!("No se pudo calcular el SHA256 (código {code})."));
    }
    // Get-FileHash imprime "HASH  ruta"; sha256sum imprime "HASH  ruta".
    let hash = output
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_uppercase();
    if hash.len() != 64 {
        return Err("El SHA256 calculado tiene un formato inesperado.".into());
    }
    Ok(hash)
}

/// Comparacion case-insensitive del hex (Get-FileHash emite mayusculas,
/// el digest de GitHub minusculas).
fn digest_matches(computed: &str, expected: &str) -> bool {
    computed.eq_ignore_ascii_case(expected)
}

/// Nombre de asset apto para unirse al directorio de Descargas (CWE-22).
///
/// El nombre viene de la respuesta de la API: sin separadores de ruta, sin
/// `..`, sin caracteres de control ni reservados de Windows, para que no
/// pueda escapar de Descargas ni escribir en otra carpeta.
fn safe_asset_filename(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return None;
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Firma de binario esperada por plataforma: `MZ` (PE) en Windows y ELF en
/// Linux (los AppImage son ELF con el payload adjunto).
///
/// Sin esta comprobación, `curl` devuelve exit 0 ante un 404/429 o un portal
/// cautivo y el cuerpo HTML se guarda como `*_setup.exe` (CWE-754): el usuario
/// creía tener el instalador y ejecutaba un archivo que no lo era.
fn looks_like_installer(bytes: &[u8], os: &str) -> bool {
    match os {
        "windows" => bytes.starts_with(b"MZ"),
        "linux" => bytes.starts_with(b"\x7fELF"),
        _ => false,
    }
}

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
    let chosen_asset = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(chosen.as_str()))
        .ok_or_else(|| tr("No se encontró la URL de descarga.", "Download URL not found.").to_string())?;
    let url = chosen_asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .ok_or_else(|| tr("No se encontró la URL de descarga.", "Download URL not found.").to_string())?
        .to_string();
    if !is_allowed_asset_url(&url) {
        return Err(tr(
            "La URL de descarga no apunta a GitHub (HTTPS) — actualización cancelada.",
            "The download URL does not point to GitHub over HTTPS — update cancelled.",
        )
        .into());
    }
    // Mismo filtro sobre el nombre elegido: se une al directorio de Descargas.
    let chosen =
        safe_asset_filename(&chosen).ok_or_else(|| tr("Nombre de archivo de actualización inválido.", "Invalid update file name.").to_string())?;

    let dest = downloads_dir()?.join(&chosen);
    // Descarga a un nombre temporal: si curl se corta a mitad o devuelve un
    // cuerpo que no es binario, en Descargas nunca queda un `.exe` a medias.
    let mut staged = dest.clone();
    staged.set_extension("part");
    log(&app, "info", format!("{} {chosen}…", tr("Descargando", "Downloading")));

    let parts: Vec<String> = vec![
        "curl".into(),
        "-L".into(),
        // --fail: un 404/429/portal cautivo NO es descarga exitosa (antes
        // guardaba la página de error como instalador con exit 0).
        "--fail".into(),
        // Solo HTTPS en la petición y en cada salto de redirección.
        "--proto".into(),
        "=https".into(),
        "--proto-redir".into(),
        "=https".into(),
        "-m".into(),
        "600".into(),
        "--retry".into(),
        "2".into(),
        "-o".into(),
        staged.display().to_string(),
        url,
    ];
    let log_file = temp_path("netfix_dl", "log");
    let mut child = spawn_capture(&parts, &log_file)
        .map_err(|e| format!("{}: {e}", tr("No se pudo iniciar curl", "Could not start curl")))?;
    let dl_code = match crate::net_ops::wait_with_timeout(&mut child, 600) {
        Some(code) => code,
        None => {
            // El `?` anterior dejaba el archivo a medias en Descargas.
            let _ = std::fs::remove_file(&staged);
            return Err(
                tr("La descarga agotó el tiempo límite (10 min).", "Download timed out (10 min).")
                    .into(),
            );
        }
    };
    let _ = read_output_file(&log_file);
    if dl_code != 0 {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("{} (código {dl_code})", tr("La descarga falló", "Download failed")));
    }
    let size = std::fs::metadata(&staged).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        let _ = std::fs::remove_file(&staged);
        return Err(offline_err("El archivo descargado está vacío — verifica tu conexión a internet.", "The downloaded file is empty — check your internet connection."));
    }
    // Cabecera: el archivo debe empezar como binario de esta plataforma.
    let mut head = [0u8; 4];
    let header_ok = std::fs::File::open(&staged)
        .and_then(|mut f| {
            use std::io::Read;
            f.read_exact(&mut head)
        })
        .is_ok()
        && looks_like_installer(&head, os_key);
    if !header_ok {
        let _ = std::fs::remove_file(&staged);
        return Err(tr(
            "El archivo descargado no es un instalador válido (respuesta de error o archivo corrupto).",
            "The downloaded file is not a valid installer (error response or corrupt file).",
        )
        .into());
    }
    // Verificacion del digest (defensa en profundidad del updater): GitHub
    // expone el sha256 de cada asset en el campo `digest`. Si la release lo
    // trae, el instalador descargado DEBE coincidir — detecta corrupcion de
    // descarga (CDN/cache) y un asset reemplazado post-publicacion. Los
    // assets viejos sin digest siguen el camino de siempre (magic bytes).
    if let Some(expected) = extract_digest(chosen_asset) {
        let computed = compute_file_hash(&staged)?;
        if !digest_matches(&computed, &expected) {
            let _ = std::fs::remove_file(&staged);
            return Err(tr(
                "El SHA256 del instalador no coincide con el publicado por GitHub - actualización cancelada (archivo corrupto o alterado).",
                "The installer SHA256 does not match the one published by GitHub - update cancelled (corrupt or tampered file).",
            )
            .into());
        }
        log(&app, "info", tr("SHA256 del instalador verificado.", "Installer SHA256 verified."));
    }
    // Solo ahora el `.exe`/AppImage definitivo aparece en Descargas.
    std::fs::rename(&staged, &dest)
        .map_err(|e| format!("{}: {e}", tr("No se pudo guardar la descarga", "Could not save the download")))?;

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
    use serde_json::json;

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
    fn extract_digest_del_asset_elegido() {
        let asset = json!({
            "name": "netfix_0.12.4_x64-setup.exe",
            "digest": "sha256:abc123def4567890abc123def4567890abc123def4567890abc123def4567890"
        });
        assert_eq!(
            extract_digest(&asset).as_deref(),
            Some("ABC123DEF4567890ABC123DEF4567890ABC123DEF4567890ABC123DEF4567890")
        );
    }

    #[test]
    fn extract_digest_none_para_assets_viejos() {
        // Los assets viejos no traen digest: None = camino de siempre
        // (magic bytes), la verificacion es defense-in-depth no un gate duro.
        let asset = json!({ "name": "netfix.exe" });
        assert_eq!(extract_digest(&asset), None);
        // Un digest que no sea sha256 no se usa (formato desconocido).
        let md5 = json!({ "name": "x", "digest": "md5:deadbeef" });
        assert_eq!(extract_digest(&md5), None);
    }

    #[test]
    fn digest_matches_case_insensitive() {
        let lower = "abc123def4567890abc123def4567890abc123def4567890abc123def4567890";
        let upper = "ABC123DEF4567890ABC123DEF4567890ABC123DEF4567890ABC123DEF4567890";
        assert!(digest_matches(upper, lower));
        assert!(digest_matches(lower, upper));
        assert!(!digest_matches(lower, "0000000000000000000000000000000000000000000000000000000000000000"));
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

    #[test]
    fn asset_url_only_https_github() {
        // Canal legítimo (los assets se entregan vía githubusercontent.com).
        assert!(is_allowed_asset_url(
            "https://github.com/cruzamilcars/netfix/releases/download/v0.12.4/NetFix_0.12.4_x64-setup.exe"
        ));
        assert!(is_allowed_asset_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/abc"
        ));
        assert!(is_allowed_asset_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset-2e65be/abc"
        ));
        // Degradación, lectura local y host ajeno: fuera (CWE-494).
        assert!(!is_allowed_asset_url(
            "http://github.com/cruzamilcars/netfix/releases/download/v1/x.exe"
        ));
        assert!(!is_allowed_asset_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_allowed_asset_url(
            "https://evil.example/NetFix_x64-setup.exe"
        ));
        // Dominio sospechoso que solo "contiene" el bueno.
        assert!(!is_allowed_asset_url(
            "https://github.com.evil.example/NetFix_x64-setup.exe"
        ));
        assert!(!is_allowed_asset_url(
            "https://github.com@evil.example/NetFix_x64-setup.exe"
        ));
        assert!(!is_allowed_asset_url(""));
    }

    #[test]
    fn asset_filename_stays_in_downloads() {
        assert_eq!(
            safe_asset_filename("NetFix_0.12.4_x64-setup.exe").as_deref(),
            Some("NetFix_0.12.4_x64-setup.exe")
        );
        assert_eq!(
            safe_asset_filename("  NetFix_0.12.4_amd64.AppImage  ").as_deref(),
            Some("NetFix_0.12.4_amd64.AppImage")
        );
        // Escape de directorio y rutas absolutas (CWE-22).
        assert!(safe_asset_filename("../../AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/evil.exe").is_none());
        assert!(safe_asset_filename("..\\evil.exe").is_none());
        assert!(safe_asset_filename("/etc/cron.d/evil").is_none());
        assert!(safe_asset_filename("..").is_none());
        assert!(safe_asset_filename(".").is_none());
        assert!(safe_asset_filename("").is_none());
        assert!(safe_asset_filename("   ").is_none());
        // Reservados de Windows y caracteres de control.
        assert!(safe_asset_filename("NetFix:setup.exe").is_none());
        assert!(safe_asset_filename("NetFix*setup.exe").is_none());
        assert!(safe_asset_filename("evil\nname.exe").is_none());
    }

    #[test]
    fn installer_magic_bytes() {
        // PE de Windows y ELF (los AppImage son ELF).
        assert!(looks_like_installer(b"MZ\x90\x00", "windows"));
        assert!(looks_like_installer(b"\x7fELF\x02\x01\x01", "linux"));
        // Página de error HTML guardada como instalador: rechazada.
        assert!(!looks_like_installer(b"<!DOCTYPE html>", "windows"));
        assert!(!looks_like_installer(b"{\"message\":\"Not Found\"}", "windows"));
        assert!(!looks_like_installer(b"PK\x03\x04", "linux"));
        assert!(!looks_like_installer(b"MZ", "linux"));
    }
}