//! Redes Wi-Fi guardadas (perfiles) con su seguridad (solo lectura).
//!
//! El usuario olvida qué redes tiene guardadas — incluidas abiertas o
//! WEP heredadas que Windows intentará en automático. NetFix las lista
//! con su nivel de seguridad (mismo criterio que la tarjeta Wi-Fi):
//! - Windows: `netsh wlan show profiles` (nombres ES/EN) + por perfil
//!   `show profile` sin `key=clear` (sin admin; la clave nunca se lee).
//! - macOS: `networksetup -listpreferredwirelessnetworks en0` (nombres;
//!   seguridad no disponible sin escaneo → null, honesto).
//! - Linux: `nmcli -t -f NAME connection show` (nombres; idem).

use serde::Serialize;
use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, read_output_file, run_capture_silent, temp_path, RunningOs};
use crate::wifi::{after_colon, security_assessment};

#[derive(Serialize)]
pub struct SavedNetwork {
    pub ssid: String,
    /// Autenticación cruda ("WPA2-Personal") si se pudo leer.
    pub auth: Option<String>,
    /// Código estable ("best"|"good"|"fair"|"weak"|"open") o None.
    pub security_level: Option<String>,
}

const MAX_PROFILES: usize = 25;

/// Extrae nombres de perfil de `netsh wlan show profiles`:
/// EN "All User Profile     : Familia" / ES "Perfil de todos los
/// usuarios     : Familia". Las secciones de directiva de grupo no
/// usan esa etiqueta y quedan fuera por construcción.
pub fn parse_profile_names(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in content.lines() {
        let lower = line.to_lowercase();
        if lower.contains("all user profile") || lower.contains("perfil de todos los usuarios") {
            if let Some(v) = after_colon(line) {
                let name = v.trim().to_string();
                if !name.is_empty() && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        if out.len() >= MAX_PROFILES {
            break;
        }
    }
    out
}

/// Autenticación de un `netsh wlan show profile <name>`:
/// EN "Authentication : WPA2-Personal" / ES "Autenticaci\u{f3}n : WPA3-Personal".
/// Aparece repetida en some builds: primera gana.
pub fn parse_profile_authentication(content: &str) -> Option<String> {
    for line in content.lines() {
        let lower = line.to_lowercase();
        if lower.contains("authentication") || lower.contains("autenticaci") {
            if let Some(v) = after_colon(line) {
                let v = v.trim().to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// macOS: líneas indentadas con el SSID tras la primera línea de cabecera
/// ("Preferred networks on en0:").
pub fn parse_networksetup_list(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, line) in content.lines().enumerate() {
        if i == 0 {
            continue; // cabecera "Preferred networks on en0:"
        }
        let name = line.trim().to_string();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
        if out.len() >= MAX_PROFILES {
            break;
        }
    }
    out
}

#[tauri::command]
pub fn saved_wifi_networks() -> Result<Vec<SavedNetwork>, String> {    match RunningOs::detect() {
        RunningOs::Windows => windows_saved(),
        RunningOs::Macos => macos_saved(),
        RunningOs::Linux => linux_saved(),
        _ => Err(tr(
            "Redes guardadas no disponibles en este sistema.",
            "Saved networks are not available on this OS.",
        )
        .to_string()),
    }
}

/// Escapa el SSID para el valor `name="..."` de netsh (las comillas dobles
/// internas se doblan, igual que en `show profile`).
fn netsh_quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Conecta a una red GUARDADA por SSID: Windows `netsh wlan connect`,
/// Linux `nmcli connection up`. macOS: sin CLI para conectar a un perfil
/// guardado sin re-introducir la clave (fallo honesto).
///
/// El usuario con la red guardada pero desconectado (reinicio del router,
/// WiFi apagado y encendido) no debe abrir cmd: conectar desde la UI es
/// la operativa natural que falta tras listar las redes.
/// Valida el SSID a conectar: trim, no vacio, max 32 bytes (estandar WiFi:
/// un SSID mas largo no puede ser un perfil real — el validate evita
/// basura larga antes de tocar netsh).
fn validate_ssid(ssid: &str) -> Result<String, String> {
    let trimmed = ssid.trim();
    if trimmed.is_empty() {
        return Err(tr(
            "Indica el SSID de la red guardada a conectar.",
            "Enter the SSID of the saved network to connect to.",
        )
        .into());
    }
    if trimmed.len() > 32 {
        return Err(tr(
            "El SSID no puede superar los 32 caracteres.",
            "The SSID cannot exceed 32 characters.",
        )
        .into());
    }
    Ok(trimmed.to_string())
}

#[tauri::command]
pub fn connect_saved_network(app: AppHandle, ssid: String) -> Result<(), String> {
    let ssid = validate_ssid(&ssid)?;
    match RunningOs::detect() {
        RunningOs::Windows => {
            let name_arg = format!("name={}", netsh_quoted(&ssid));
            let out = temp_path("netfix_wlan_connect", "log");
            let code = run_capture_silent(
                &["netsh", "wlan", "connect", &name_arg],
                &out,
            );
            let content = read_output_file(&out);
            if code.is_ok() && content.to_lowercase().contains("completado satisfactoriamente")
                || code.is_ok() && content.to_lowercase().contains("completed successfully")
            {
                log(&app, "success", format!("{}: {ssid}", tr("Conectando a", "Connecting to")));
                Ok(())
            } else {
                Err(tr(
                    &format!("No se pudo conectar a {ssid}. Verifica que el perfil exista y el adaptador Wi-Fi este activo."),
                    &format!("Could not connect to {ssid}. Verify the profile exists and the Wi-Fi adapter is active."),
                )
                .to_string())
            }
        }
        RunningOs::Linux => {
            let out = temp_path("netfix_nmcli_up", "log");
            let code = run_capture_silent(&["nmcli", "connection", "up", &ssid], &out);
            if code.is_ok() {
                log(&app, "success", format!("{}: {ssid}", tr("Conectando a", "Connecting to")));
                Ok(())
            } else {
                Err(tr(
                    &format!("No se pudo conectar a {ssid}."),
                    &format!("Could not connect to {ssid}."),
                )
                .to_string())
            }
        }
        _ => Err(tr(
            "Conectar a redes guardadas no esta disponible en este sistema.",
            "Connecting to saved networks is not available on this OS.",
        )
        .into()),
    }
}

fn windows_saved() -> Result<Vec<SavedNetwork>, String> {
    let out = temp_path("netfix_wlans", "log");
    let code = run_capture_silent(&["netsh", "wlan", "show", "profiles"], &out);
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Err(tr(
            "No se pudieron listar los perfiles Wi-Fi.",
            "Could not list Wi-Fi profiles.",
        )
        .to_string());
    }
    let mut networks = Vec::new();
    for name in parse_profile_names(&content) {
        let pout = temp_path("netfix_wlanp", "log");
        let name_arg = format!("name=\"{}\"", name.replace('"', "\"\""));
        let pcode = run_capture_silent(
            &["netsh", "wlan", "show", "profile", &name_arg],
            &pout,
        );
        let pcontent = read_output_file(&pout);
        let auth = if pcode.is_ok() {
            parse_profile_authentication(&pcontent)
        } else {
            None
        };
        networks.push(SavedNetwork {
            security_level: auth.as_deref().and_then(security_assessment).map(str::to_string),
            ssid: name,
            auth,
        });
    }
    Ok(networks)
}

fn macos_saved() -> Result<Vec<SavedNetwork>, String> {
    let out = temp_path("netfix_prefwl", "log");
    let code = run_capture_silent(
        &["networksetup", "-listpreferredwirelessnetworks", "en0"],
        &out,
    );
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Err(tr(
            "No se pudieron listar las redes preferidas.",
            "Could not list preferred networks.",
        )
        .to_string());
    }
    Ok(parse_networksetup_list(&content)
        .into_iter()
        .map(|ssid| SavedNetwork { ssid, auth: None, security_level: None })
        .collect())
}

fn linux_saved() -> Result<Vec<SavedNetwork>, String> {
    let out = temp_path("netfix_nmcli", "log");
    let code = run_capture_silent(
        &["nmcli", "-t", "-f", "NAME", "connection", "show"],
        &out,
    );
    let content = read_output_file(&out);
    if code.is_err() {
        return Err(tr(
            "nmcli no está disponible para listar conexiones.",
            "nmcli is not available to list connections.",
        )
        .to_string());
    }
    Ok(content
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .take(MAX_PROFILES)
        .map(|ssid| SavedNetwork { ssid, auth: None, security_level: None })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_profile_names_es_real() {
        // Salida real capturada en Windows en espanol.
        let out = "\
Perfiles de usuario\r
-------------------\r
    Perfil de todos los usuarios     : Familia Duarte \r
    Perfil de todos los usuarios     : HASOTEK\r
    Perfil de todos los usuarios     : Familia Duarte \r
";
        assert_eq!(parse_profile_names(out), vec!["Familia Duarte", "HASOTEK"]);
    }

    #[test]
    fn parse_profile_names_en_y_grupo_fuera() {
        let out = "\
Group policy profiles (read only)\r
    <None>\r
User profiles\r
    All User Profile     : HomeNet\r
";
        assert_eq!(parse_profile_names(out), vec!["HomeNet"]);
    }

    #[test]
    fn parse_authentication_es_y_en() {
        assert_eq!(
            parse_profile_authentication("    Autenticaci\u{f3}n                  : WPA3-Personal\n"),
            Some("WPA3-Personal".into())
        );
        assert_eq!(
            parse_profile_authentication("    Authentication : WPA2-Personal\n"),
            Some("WPA2-Personal".into())
        );
        assert_eq!(parse_profile_authentication("sin auth aqui"), None);
    }

    #[test]
    fn parse_networksetup_skips_header() {
        let out = "Preferred networks on en0:\n\tHomeNet\n\tCafeWifi\n";
        assert_eq!(parse_networksetup_list(out), vec!["HomeNet", "CafeWifi"]);
    }

    #[test]
    fn netsh_quoted_escapa_comillas_dobles() {
        // El SSID con comillas dobles internas se dobla (""), igual que en
        // show profile — sin escape, netsh interpretaria el cierre.
        assert_eq!(netsh_quoted("Familia"), "\"Familia\"");
        assert_eq!(netsh_quoted("mi \"red\""), "\"mi \"\"red\"\"\"");
    }

    #[test]
    fn validate_ssid_acepta_trim_y_rechaza_vacio_y_largo() {
        // Trim: espacios fuera.
        assert_eq!(validate_ssid("  Familia  ").unwrap(), "Familia");
        // Vacio/solo espacios: rechazado.
        assert!(validate_ssid("").is_err());
        assert!(validate_ssid("   ").is_err());
        // > 32 bytes: rechazado (estandar WiFi).
        let largo = "x".repeat(33);
        assert!(validate_ssid(&largo).is_err());
        // 32 exactos: ok.
        assert_eq!(validate_ssid(&"x".repeat(32)).unwrap(), "x".repeat(32));
    }
}
