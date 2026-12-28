//! Administración de Fritz!Box vía TR-064 (UPnP SOAP over HTTP).
//!
//! TR-064: servicio de administración remota en Fritz!Box.
//! - Puerto: 49000
//! - Auth: challenge-response MD5
//! - Servicios: WLANConfiguration, LANConfigSecurity,DeviceInfo

use serde::Serialize;
use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, read_output_file, run_capture_silent, temp_path};

const FRITZ_PORT: u16 = 49000;

// ────────────────────────────── Modelos ────

#[derive(Serialize, Clone, Default)]
pub struct FritzInfo {
    pub detected: bool,
    pub model: String,
    pub firmware: String,
    pub ip: String,
}

#[derive(Serialize, Clone, Default)]
pub struct WifiConfig {
    pub ssid: String,
    pub channel: String,
    pub encryption: String,
    pub hidden: bool,
}

#[derive(Serialize, Clone)]
pub struct RouterAdminResult {
    pub ok: bool,
    pub message: String,
}

// ────────────────────────────── Detección Fritz!Box ────

#[tauri::command]
pub fn detect_fritz(app: AppHandle) -> Result<FritzInfo, String> {
    let gw = detect_gateway_ip(&app)?;
    log(&app, "info", format!("{}: {gw}:{FRITZ_PORT}", tr("Consultando TR-064 en", "Querying TR-064 on")));

    let desc_url = format!("http://{gw}:{FRITZ_PORT}/tr64desc.xml");
    let out = temp_path("netfix_fritz_desc", "log");
    let code = run_capture_silent(&["curl", "-s", "-m", "3", &desc_url].as_slice(), &out);
    let exit = code.unwrap_or(1);
    if exit != 0 {
        log(&app, "warn", tr("TR-064 no disponible en el gateway", "TR-064 not available on gateway"));
        return Ok(FritzInfo::default());
    }

    let xml = read_output_file(&out);
    if xml.is_empty() || !xml.contains("Fritz") {
        log(&app, "info", tr("Gateway no es Fritz!Box", "Gateway is not a Fritz!Box"));
        return Ok(FritzInfo::default());
    }

    let model = extract_xml(&xml, "modelName").unwrap_or_default();
    let firmware = extract_xml(&xml, "softwareVersion").unwrap_or_default();
    log(&app, "success", format!("Fritz!Box detectado: {model} (FW {firmware})"));

    Ok(FritzInfo { detected: true, model, firmware, ip: gw })
}

fn detect_gateway_ip(app: &AppHandle) -> Result<String, String> {
    let os = crate::net_ops::RunningOs::detect();
    match os {
        crate::net_ops::RunningOs::Windows => windows_gateway(app),
        crate::net_ops::RunningOs::Linux | crate::net_ops::RunningOs::Macos => unix_gateway(app),
        _ => Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    }
}

fn windows_gateway(app: &AppHandle) -> Result<String, String> {
    let out = temp_path("netfix_route", "log");
    let _ = run_capture_silent(&["ipconfig"].as_slice(), &out);
    let content = read_output_file(&out);
    parse_windows_gateway(&content).map(|ip| {
        log(app, "info", format!("{}: {ip}", tr("Gateway detectado", "Gateway detected")));
        ip
    }).ok_or_else(|| tr("No se detectó gateway predeterminado", "No default gateway detected").to_string())
}

/// Puerta de enlace desde `ipconfig` localizado (EN "Default Gateway" /
/// ES "Puerta de enlace predeterminada"). Multiples adaptadores: se
/// prefiere el primer gateway IPv4 valido; si solo hay IPv6 link-local
/// (fe80::1%3, comun con DHCPv6-only), se devuelve sin el zone-id.
/// Las lineas con valor vacio (VPNs sin gateway) se ignoran.
pub fn parse_windows_gateway(content: &str) -> Option<String> {
    let mut ipv6_fallback: Option<String> = None;
    for line in content.lines() {
        let lower = line.to_lowercase();
        if !(lower.contains("default gateway") || lower.contains("puerta de enlace")) {
            continue;
        }
        // El valor va tras el separador " : " (el ultimo): con IPv6 los ':'
        // internos no deben confundirse con el separador de la etiqueta.
        let value = match line.rfind(" : ") {
            Some(idx) => line[idx + 3..].trim(),
            None => match line.rfind(':') {
                Some(idx) => line[idx + 1..].trim(),
                None => continue,
            },
        };
        if value.is_empty() {
            continue;
        }
        let token = value.split_whitespace().next().unwrap_or("");
        let host = token.split('%').next().unwrap_or(token);
        let Some(safe) = sanitize_gateway_host(host) else {
            continue;
        };
        if safe.contains(':') {
            if ipv6_fallback.is_none() {
                ipv6_fallback = Some(safe);
            }
        } else {
            return Some(safe);
        }
    }
    ipv6_fallback
}

fn unix_gateway(app: &AppHandle) -> Result<String, String> {
    let out = temp_path("netfix_route", "log");
    let _ = run_capture_silent(&["ip", "route", "show", "default"].as_slice(), &out);
    let content = read_output_file(&out);
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("default") {
            if let Some(pos) = rest.find("via ") {
                let after_via = &rest[pos + 4..];
                if let Some(gw) = after_via.split_whitespace().next() {
                    log(app, "info", format!("{}: {gw}", tr("Gateway detectado", "Gateway detected")));
                    return Ok(gw.to_string());
                }
            }
        }
    }
    Err(tr("No se detectó gateway predeterminado", "No default gateway detected").into())
}

// ────────────────────────────── TR-064 Session ────

struct Tr064Session {
    gateway: String,
    session_id: String,
}

impl Tr064Session {
    fn new(gateway: &str) -> Self {
        Self { gateway: gateway.to_string(), session_id: String::new() }
    }

    fn control_url(&self, service: &str) -> String {
        let desc_url = format!("http://{}:{}/tr64desc.xml", self.gateway, FRITZ_PORT);
        let out = temp_path("netfix_tr64_ctrl", "log");
        let _ = run_capture_silent(&["curl", "-s", "-m", "3", &desc_url].as_slice(), &out);
        let xml = read_output_file(&out);

        // Busca el service type y extrae controlURL
        let type_patterns = match service {
            "wlan" => vec!["WANIPConnection", "WLANConfiguration"],
            "lan" => vec!["LANConfigSecurity"],
            "device" => vec!["DeviceInfo"],
            _ => vec![service],
        };
        for pattern in &type_patterns {
            if let Some(url) = extract_control_url(&xml, pattern) {
                return url;
            }
        }
        // Fallback: primer controlURL que encuentre
        if let Some(pos) = xml.find("<controlURL>") {
            let rest = &xml[pos + 12..];
            if let Some(end) = rest.find("</controlURL>") {
                return rest[..end].trim().to_string();
            }
        }
        "/tr64desc.xml".to_string()
    }

    fn authenticate(&mut self, password: &str) -> Result<(), String> {
        // Paso 1: Obtener challenge
        let info_url = format!("http://{}:{}/login_sid.lua?sid=", self.gateway, FRITZ_PORT);
        let out = temp_path("netfix_fritz_login", "log");
        let _ = run_capture_silent(&["curl", "-s", "-m", "5", &info_url].as_slice(), &out);
        let xml = read_output_file(&out);

        let challenge = extract_xml(&xml, "Challenge").unwrap_or_default();
        if challenge.is_empty() {
            return Err(tr("No se pudo obtener challenge de autenticación", "Could not get authentication challenge").into());
        }

        // Paso 2: MD5(challenge + "-" + password)
        let hash_input = format!("{challenge}-{password}");
        let digest = md5::compute(hash_input.as_bytes());
        let hex_digest = format!("{:x}", digest);
        let response = format!("{challenge}-{hex_digest}");

        // Paso 3: Login
        let login_url = format!(
            "http://{}:{}/login_sid.lua?sid=&response={}",
            self.gateway, FRITZ_PORT, response
        );
        let out2 = temp_path("netfix_fritz_auth", "log");
        let _ = run_capture_silent(&["curl", "-s", "-m", "5", &login_url].as_slice(), &out2);
        let auth_xml = read_output_file(&out2);

        if let Some(sid) = extract_xml(&auth_xml, "SID") {
            if sid != "0000000000000000" && !sid.is_empty() {
                self.session_id = sid;
                return Ok(());
            }
        }
        Err(tr("Autenticación fallida — verifica la contraseña de la Fritz!Box",
               "Authentication failed — check the Fritz!Box password").into())
    }

    fn soap_action(&self, control_url: &str, action: &str, body: &str) -> Result<String, String> {
        let url = format!("http://{}:{}{control_url}", self.gateway, FRITZ_PORT);
        soap_post(&url, action, body, &self.session_id)
    }
}

/// Envelope SOAP TR-064: envuelve el cuerpo interior con el action y el
/// session ID. Funcion pura: el wire format se testea sin router.
fn build_soap_envelope(action: &str, inner: &str, session_id: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:{action} xmlns:u="urn:schemas-upnp-org:service:WLANConfiguration:1">
      {inner}
      <NewSessionID>{session_id}</NewSessionID>
    </u:{action}>
  </s:Body>
</s:Envelope>"#
    )
}

/// POST SOAP por curl. El body viaja por ARCHIVO TEMP (`--data-binary @file`),
/// nunca por argv del proceso: la WiFi key nueva y el hash de sesion serian
/// visibles en la lista de procesos para cualquier proceso del mismo usuario
/// (CWE-214). El archivo se borra SIEMPRE, incluso si curl falla: el XML con
/// el SessionID (y la clave nueva al cambiarla) no puede quedar en %TEMP%
/// (CWE-459, cleanup incompleto).
///
/// Bug corregido aqui: antes era `curl -d <ruta>` SIN el prefijo `@`, de modo
/// que curl enviaba LA RUTA como body literal — el envelope SOAP real nunca
/// llegaba al router y toda accion de administracion fallaba (o peor, el
/// router respondia un error parseado como vacio).
fn soap_post(url: &str, action: &str, inner: &str, session_id: &str) -> Result<String, String> {
    let soap_body = build_soap_envelope(action, inner, session_id);
    let body_file = temp_path("netfix_tr64_body", "xml");
    std::fs::write(&body_file, &soap_body).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_tr64_soap", "log");
    let code = run_capture_silent(&[
        "curl", "-s", "-m", "10",
        "-H", "Content-Type: text/xml; charset=\"utf-8\"",
        "-H", &format!("SOAPAction: \"urn:schemas-upnp-org:service:WLANConfiguration:1#{action}\""),
        "--data-binary", &format!("@{}", body_file.display()),
        url,
    ].as_slice(), &out);

    // El XML con credenciales de sesion no persiste mas alla del request.
    let _ = std::fs::remove_file(&body_file);

    let exit = code.unwrap_or(1);
    let body_result = read_output_file(&out);
    if exit != 0 {
        eprintln!("[TR-064] SOAP {action}: curl exit={exit}");
    }
    Ok(body_result)
}

// ────────────────────────────── XML Helpers ────

fn extract_xml(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(start) = xml.find(&open) {
        let rest = &xml[start + open.len()..];
        if let Some(end) = rest.find(&close) {
            let value = rest[..end].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn extract_control_url(xml: &str, service_type: &str) -> Option<String> {
    if let Some(pos) = xml.find(service_type) {
        let rest = &xml[pos..];
        if let Some(start) = rest.find("<controlURL>") {
            let after = &rest[start + 12..];
            if let Some(end) = after.find("</controlURL>") {
                return Some(after[..end].trim().to_string());
            }
        }
    }
    None
}

fn extract_tag_text(xml: &str, tag: &str) -> Option<String> {
    extract_xml(xml, tag)
}

/// Escape XML para valores interpolados en cuerpos SOAP (TR-064). Sin esto,
/// un SSID o password con `</NewKey>` (o una `&` legítima de una WPA key)
/// alteraba la config que el router aplicaba: inyección XML hacia la
/// configuración del router, y requests rotos con caracteres comunes.
pub fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}


// ────────────────────────────── WiFi Config ────

#[tauri::command]
pub fn fritz_get_wifi(app: AppHandle, password: String) -> Result<WifiConfig, String> {
    let gw = detect_gateway_ip(&app)?;
    let mut session = Tr064Session::new(&gw);
    session.authenticate(&password)?;

    let ctrl = session.control_url("wlan");
    log(&app, "info", tr("Obteniendo configuración Wi-Fi...", "Getting Wi-Fi configuration..."));

    let body = "<NewAssociatedDeviceIndex>0</NewAssociatedDeviceIndex>";
    let xml = session.soap_action(&ctrl, "GetInfo", body)?;

    let ssid = extract_tag_text(&xml, "NewSSID").unwrap_or_default();
    let channel = extract_tag_text(&xml, "NewChannel").unwrap_or_default();
    let encryption = extract_tag_text(&xml, "NewEncryption").unwrap_or_default();
    let hidden_str = extract_tag_text(&xml, "NewHidden").unwrap_or_default();
    let hidden = hidden_str == "1" || hidden_str.to_lowercase() == "true";

    log(&app, "success", format!("{}: SSID={ssid}, Ch={channel}", tr("Wi-Fi configuración obtenida", "Wi-Fi config obtained")));

    Ok(WifiConfig { ssid, channel, encryption, hidden })
}

#[tauri::command]
pub fn fritz_set_ssid(app: AppHandle, password: String, new_ssid: String) -> Result<RouterAdminResult, String> {
    if new_ssid.is_empty() || new_ssid.len() > 32 {
        return Err(tr("SSID debe tener 1-32 caracteres", "SSID must be 1-32 characters").into());
    }
    let gw = detect_gateway_ip(&app)?;
    let mut session = Tr064Session::new(&gw);
    session.authenticate(&password)?;

    let ctrl = session.control_url("wlan");
    log(&app, "info", format!("{}: {new_ssid}", tr("Cambiando SSID a", "Changing SSID to")));

    let body = format!("<NewSSID>{}</NewSSID><NewChannel>0</NewChannel><NewEncryption>1</NewEncryption>", xml_escape(&new_ssid));
    let xml = session.soap_action(&ctrl, "SetConfig", &body)?;

    let result = if xml.contains("Error") || xml.contains("Fault") {
        let msg = extract_tag_text(&xml, "errorDescription")
            .or_else(|| extract_tag_text(&xml, "faultstring"))
            .unwrap_or_else(|| tr("Error desconocido del router", "Unknown router error").to_string());
        log(&app, "error", format!("SetSSID falló: {msg}"));
        RouterAdminResult { ok: false, message: msg }
    } else {
        log(&app, "success", format!("{} {new_ssid}", tr("SSID cambiado a", "SSID changed to")));
        RouterAdminResult { ok: true, message: format!("{} {new_ssid}", tr("SSID cambiado a", "SSID changed to")) }
    };

    Ok(result)
}

#[tauri::command]
pub fn fritz_set_channel(app: AppHandle, password: String, channel: u32) -> Result<RouterAdminResult, String> {
    if channel < 1 || channel > 165 {
        return Err(tr("Canal inválido (1-165)", "Invalid channel (1-165)").into());
    }
    let gw = detect_gateway_ip(&app)?;
    let mut session = Tr064Session::new(&gw);
    session.authenticate(&password)?;

    let ctrl = session.control_url("wlan");
    log(&app, "info", format!("{}: {channel}", tr("Cambiando canal Wi-Fi a", "Changing Wi-Fi channel to")));

    // Obtener SSID actual
    let info_body = "<NewAssociatedDeviceIndex>0</NewAssociatedDeviceIndex>";
    let info_xml = session.soap_action(&ctrl, "GetInfo", info_body)?;
    let current_ssid = extract_tag_text(&info_xml, "NewSSID").unwrap_or_default();

    let body = format!("<NewSSID>{}</NewSSID><NewChannel>{channel}</NewChannel><NewEncryption>1</NewEncryption>", xml_escape(&current_ssid));
    let xml = session.soap_action(&ctrl, "SetConfig", &body)?;

    let result = if xml.contains("Error") || xml.contains("Fault") {
        let msg = extract_tag_text(&xml, "errorDescription")
            .or_else(|| extract_tag_text(&xml, "faultstring"))
            .unwrap_or_else(|| tr("Error desconocido del router", "Unknown router error").to_string());
        log(&app, "error", format!("SetChannel falló: {msg}"));
        RouterAdminResult { ok: false, message: msg }
    } else {
        log(&app, "success", format!("{} {channel}", tr("Canal cambiado a", "Channel changed to")));
        RouterAdminResult { ok: true, message: format!("{} {channel}", tr("Canal cambiado a", "Channel changed to")) }
    };

    Ok(result)
}

#[tauri::command]
pub fn fritz_set_password(app: AppHandle, current_password: String, new_password: String) -> Result<RouterAdminResult, String> {
    if new_password.is_empty() || new_password.len() > 63 {
        return Err(tr("Contraseña debe tener 1-63 caracteres", "Password must be 1-63 characters").into());
    }
    let gw = detect_gateway_ip(&app)?;
    let mut session = Tr064Session::new(&gw);
    session.authenticate(&current_password)?;

    let ctrl = session.control_url("wlan");
    log(&app, "info", tr("Cambiando contraseña Wi-Fi...", "Changing Wi-Fi password..."));

    let body = format!("<NewKey>{}</NewKey><NewKeyType>1</NewKeyType>", xml_escape(&new_password));
    let xml = session.soap_action(&ctrl, "SetSecurityKeys", &body)?;

    let result = if xml.contains("Error") || xml.contains("Fault") {
        let msg = extract_tag_text(&xml, "errorDescription")
            .or_else(|| extract_tag_text(&xml, "faultstring"))
            .unwrap_or_else(|| tr("Error desconocido del router", "Unknown router error").to_string());
        log(&app, "error", format!("SetPassword falló: {msg}"));
        RouterAdminResult { ok: false, message: msg }
    } else {
        log(&app, "success", tr("Contraseña Wi-Fi cambiada", "Wi-Fi password changed"));
        RouterAdminResult { ok: true, message: tr("Contraseña Wi-Fi cambiada", "Wi-Fi password changed").to_string() }
    };

    Ok(result)
}

// ────────────────────────────── Abrir Panel ────

#[tauri::command]
pub fn open_router_panel(app: AppHandle) -> Result<String, String> {
    let gw = detect_gateway_ip(&app)?;
    // El gateway sale de parsear la tabla de rutas del SO: un rogue DHCP o
    // una entrada envenenada puede traer metacaracteres. Sin validacion
    // estricta, la IP interpolada en un comando es inyeccion de comandos.
    let host = sanitize_gateway_host(&gw).ok_or_else(|| {
        tr(
            "Gateway con formato inválido; no se abre el panel.",
            "Gateway has an invalid format; panel not opened.",
        )
        .to_string()
    })?;
    let url = format!("http://{host}");
    log(&app, "info", format!("{}: {url}", tr("Abriendo panel del router", "Opening router panel")));

    // Sin shell: arg separado + binario que abre URLs directo (cmd /C start
    // es interpolable y macOS no tiene xdg-open).
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }

    Ok(url)
}

/// Valida que `gw` sea un host seguro para abrir como `http://{host}`:
/// IPv4 estricta (4 octetos 0-255), IPv6 (hex + `:`, brackets opcionales) o
/// hostname RFC-1123 suelto (letras/dígitos/guiones + al menos 2 etiquetas).
/// Rechaza todo lo demás — metacaracteres de shell (`& " ' ; % | $`),
/// espacios y strings vacíos no pasan: devuelve None y el panel no se abre.
pub fn sanitize_gateway_host(gw: &str) -> Option<String> {
    let host = gw.trim().trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || host.len() > 253 {
        return None;
    }
    // Charset único seguro: alfanuméricos, punto, guion y dos puntos. Cualquier
    // metacaracter de shell muere aquí.
    if host
        .bytes()
        .any(|b| !(b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b':'))
    {
        return None;
    }
    if host.contains(':') {
        // IPv6: solo hex y ':'; ':::' nunca es válido.
        if host.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') && !host.contains(":::") {
            return Some(host.to_ascii_lowercase());
        }
        return None;
    }
    let octets: Vec<&str> = host.split('.').collect();
    let looks_ipv4 =
        octets.len() == 4 && octets.iter().all(|o| !o.is_empty() && o.len() <= 3 && o.bytes().all(|b| b.is_ascii_digit()));
    if looks_ipv4 {
        // Rango estricto 0-255: "999.1.1.1" no abre nada.
        if octets.iter().all(|o| o.parse::<u16>().map(|v| v <= 255).unwrap_or(false)) {
            return Some(host.to_string());
        }
        return None;
    }
    // Hostname: etiquetas no vacías, <=63, sin guiones en los bordes,
    // y al menos 2 etiquetas ("localhost" pelado no abre panel).
    for label in &octets {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return None;
        }
    }
    if octets.len() < 2 {
        return None;
    }
    // "192.168.1" es una IPv4 truncada, no un hostname: todas las etiquetas
    // numericas exigen exactamente 4 octetos.
    if octets.iter().all(|o| o.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(host.to_string())
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escape_neutraliza_inyeccion() {
        // Vector de inyeccion: cerrar el tag y colar config extra.
        let evil = "x</NewSSID><NewKey>hackeada</NewKey><NewSSID>y";
        let escaped = xml_escape(evil);
        assert!(!escaped.contains("</NewSSID>"));
        assert!(escaped.contains("&lt;/NewSSID&gt;"));

        // Caracteres legitimos de una WPA key dejan de romper el SOAP.
        assert_eq!(xml_escape("abc&123<def>\"ghi\"'j"), "abc&amp;123&lt;def&gt;&quot;ghi&quot;&apos;j");
        // Texto limpio sale intacto (cero regresion).
        assert_eq!(xml_escape("MiRed-5G"), "MiRed-5G");
    }

    #[test]
    fn parse_windows_gateway_es_y_en_multilinea() {
        // ipconfig en espanol con varias tarjetas: vacios ignorados.
        let es = "\
Adaptador desconocido Tailscale:\r
   Puerta de enlace predeterminada . . . . . : \r
Adaptador de LAN inal\u{e1}mbrica Wi-Fi:\r
   Puerta de enlace predeterminada . . . . . : 192.168.100.1\r
";
        assert_eq!(parse_windows_gateway(es).as_deref(), Some("192.168.100.1"));

        // EN clasico.
        let en = "   Default Gateway . . . . . . . . . : 10.0.0.1\n";
        assert_eq!(parse_windows_gateway(en).as_deref(), Some("10.0.0.1"));

        // Solo IPv6 link-local (caso real del reporte): zone-id fuera.
        let v6 = "   Puerta de enlace predeterminada . . . . . : fe80::1%3\n";
        assert_eq!(parse_windows_gateway(v6).as_deref(), Some("fe80::1"));

        // Prefiere IPv4 aunque un IPv6 aparezca antes.
        let mixed = "   Default Gateway . . . : fe80::1%12\n   Default Gateway . . . : 172.16.0.1\n";
        assert_eq!(parse_windows_gateway(mixed).as_deref(), Some("172.16.0.1"));

        assert_eq!(parse_windows_gateway(""), None);
        assert_eq!(parse_windows_gateway("sin gateway aqui"), None);
    }

    #[test]
    fn sanitize_gateway_accepts_ipv4_hostname_ipv6() {
        assert_eq!(
            sanitize_gateway_host("192.168.1.1").as_deref(),
            Some("192.168.1.1")
        );
        assert_eq!(sanitize_gateway_host(" 10.0.0.254 ").as_deref(), Some("10.0.0.254"));
        assert_eq!(sanitize_gateway_host("fritz.box").as_deref(), Some("fritz.box"));
        assert_eq!(
            sanitize_gateway_host("fe80::1").as_deref(),
            Some("fe80::1")
        );
        assert_eq!(
            sanitize_gateway_host("[fe80::1]").as_deref(),
            Some("fe80::1")
        );
    }

    #[test]
    fn sanitize_gateway_rejects_shell_metacharacters() {
        // La via de inyeccion: un gateway envenenado con metacaracteres no
        // debe llegar nunca a un comando.
        for evil in [
            "1.2.3.4&calc",
            "1.2.3.4 && start evil",
            "http://evil/#x",
            "1.2.3.4|calc",
            "a;b",
            "a b",
            "\"quoted\"",
            "%PATH%",
            "$HOME",
            "1.2.3.4\r\n evil",
        ] {
            assert!(sanitize_gateway_host(evil).is_none(), "paso: {evil}");
        }
    }

    #[test]
    fn sanitize_gateway_rejects_invalid_ranges_and_shapes() {
        // IPv4 fuera de rango y formas ambiguas no abren nada.
        assert!(sanitize_gateway_host("999.1.1.1").is_none());
        assert!(sanitize_gateway_host("192.168.1").is_none()); // 3 octetos
        assert!(sanitize_gateway_host("192.168.1.256").is_none());
        assert!(sanitize_gateway_host("localhost").is_none()); // 1 etiqueta
        assert!(sanitize_gateway_host("").is_none());
        assert!(sanitize_gateway_host("   ").is_none());
        assert!(sanitize_gateway_host("-bad.lan").is_none());
        assert!(sanitize_gateway_host("bad-.lan").is_none());
    }

    #[test]
    fn extract_xml_basic() {
        let xml = r#"<root><SSID>MeinWLAN</SSID><Channel>6</Channel></root>"#;
        assert_eq!(extract_xml(xml, "SSID"), Some("MeinWLAN".into()));
        assert_eq!(extract_xml(xml, "Channel"), Some("6".into()));
        assert_eq!(extract_xml(xml, "Missing"), None);
    }

    #[test]
    fn extract_xml_empty_value() {
        let xml = r#"<root><SSID></SSID></root>"#;
        assert_eq!(extract_xml(xml, "SSID"), None);
    }

    #[test]
    fn extract_control_url_basic() {
        let xml = r#"<root><service><controlURL>/tr64desc.xml</controlURL></service></root>"#;
        assert_eq!(extract_control_url(xml, "service"), Some("/tr64desc.xml".into()));
    }

    #[test]
    fn md5_challenge_response() {
        // RFC 1321 test vector: ""
        let empty = md5::compute(b"");
        assert_eq!(format!("{:x}", empty), "d41d8cd98f00b204e9800998ecf8427e");

        // Fritz!Box challenge-response pattern
        let challenge = "1234567890";
        let password = "testpassword";
        let input = format!("{challenge}-{password}");
        let digest = md5::compute(input.as_bytes());
        let hex = format!("{:x}", digest);
        assert_eq!(hex.len(), 32);
    }

    #[test]
    fn soap_envelope_wire_format() {
        let envelope = build_soap_envelope("GetInfo", "<NewX>1</NewX>", "sid-1234");
        assert!(envelope.starts_with("<?xml version=\"1.0\"?>"));
        assert!(envelope.contains("<u:GetInfo xmlns:u=\"urn:schemas-upnp-org:service:WLANConfiguration:1\">"));
        assert!(envelope.contains("<NewX>1</NewX>"));
        assert!(envelope.contains("<NewSessionID>sid-1234</NewSessionID>"));
        assert!(envelope.contains("</u:GetInfo>"));
        assert!(envelope.contains("</s:Envelope>"));
    }

    /// SOAP end-to-end contra un mock HTTP local: el body que LLEGA al
    /// servidor es el envelope XML completo (no la ruta del archivo temp,
    /// que es lo que curl enviaba con `-d <ruta>` sin `@`), y el archivo
    /// temp con el SessionID no sobrevive al request.
    #[test]
    fn soap_post_delivers_envelope_and_cleans_up() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        // Partir limpio: un run anterior (o una ejecucion con el bug) pudo
        // dejar residuos netfix_tr64_body* en %TEMP%; la asercion de cleanup
        // mide los que ESTE request deje, no el historial del disco.
        for entry in std::fs::read_dir(std::env::temp_dir()).expect("temp dir").flatten() {
            if entry.file_name().to_string_lossy().starts_with("netfix_tr64_body") {
                let _ = std::fs::remove_file(entry.path());
            }
        }

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let addr = listener.local_addr().expect("addr");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 8192];
            let mut request = Vec::new();
            loop {
                let n = stream.read(&mut buf).expect("read");
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(pos) = find_headers_end(&request) {
                    let clen = content_length(&request, pos);
                    if request.len() >= pos + 4 + clen {
                        break;
                    }
                }
            }
            let body = b"<?xml version=\"1.0\"?><s:Envelope><mock/></s:Envelope>";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(response.as_bytes()).expect("write head");
            stream.write_all(body).expect("write body");
            request
        });

        let url = format!("http://{addr}/upnp/control/wlanconfig1");
        let result = soap_post(&url, "GetInfo", "<NewX>7</NewX>", "sid-abc-999").expect("soap_post ok");
        assert!(result.contains("<mock/>"), "respuesta del mock no leida: {result}");

        let request = server.join().expect("mock thread");
        let request_str = String::from_utf8_lossy(&request);
        assert!(
            request_str.contains("SOAPAction: \"urn:schemas-upnp-org:service:WLANConfiguration:1#GetInfo\""),
            "SOAPAction header ausente: {request_str}"
        );
        // El fix: `-d <ruta>` enviaba la RUTA; con --data-binary @file llega el XML.
        assert!(
            request_str.contains("<u:GetInfo xmlns:u=\"urn:schemas-upnp-org:service:WLANConfiguration:1\">"),
            "el envelope SOAP real no llego al servidor (curl mando la ruta?): {request_str}"
        );
        assert!(request_str.contains("<NewX>7</NewX>"), "inner body ausente: {request_str}");
        assert!(
            request_str.contains("<NewSessionID>sid-abc-999</NewSessionID>"),
            "session id ausente: {request_str}"
        );

        // Cleanup: ningun netfix_tr64_body*.xml debe sobrevivir al request.
        let leftovers: Vec<_> = std::fs::read_dir(std::env::temp_dir())
            .expect("temp dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("netfix_tr64_body"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "body temp con SessionID sin borrar: {:?}",
            leftovers.iter().map(|e| e.file_name()).collect::<Vec<_>>()
        );
    }

    fn find_headers_end(request: &[u8]) -> Option<usize> {
        request.windows(4).position(|w| w == b"\r\n\r\n")
    }

    fn content_length(request: &[u8], headers_end: usize) -> usize {
        let headers = String::from_utf8_lossy(&request[..headers_end]).to_lowercase();
        headers
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }
}
