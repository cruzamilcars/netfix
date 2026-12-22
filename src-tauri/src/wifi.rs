//! Estado de la conexión Wi-Fi activa por plataforma.
//!
//! - Windows: `netsh wlan show interfaces` (salida localizada es/en).
//! - macOS: `airport -I`.
//! - Linux: `iw dev <iface> link|info` (iw es el estándar moderno).

use serde::Serialize;

use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

#[derive(Serialize)]
pub struct WifiInfo {
    pub connected: bool,
    pub ssid: Option<String>,
    pub bssid: Option<String>,
    /// Windows reporta calidad de señal en % (0-100).
    pub signal_percent: Option<u32>,
    /// macOS y Linux reportan dBm (negativo, -30 excelente … -90 inutilizable).
    pub signal_dbm: Option<i32>,
    pub channel: Option<String>,
    pub band: Option<String>,
    pub radio_type: Option<String>,
    /// Generación normalizada ("Wi-Fi 7", "Wi-Fi 6/6E" …) o None si no se
    /// reconoce. Neutra al idioma: la calcula el backend con [`wifi_generation`].
    pub wifi_generation: Option<String>,
    pub auth: Option<String>,
    /// Código de nivel de seguridad ("best" | "good" | "fair" | "weak" | "open")
    /// o None si no se reconoce. La etiqueta ES/EN vive en el frontend.
    pub security_level: Option<String>,
    pub tx_rate_mbps: Option<u32>,
    pub rx_rate_mbps: Option<u32>,
}

fn empty_info() -> WifiInfo {
    WifiInfo {
        connected: false,
        ssid: None,
        bssid: None,
        signal_percent: None,
        signal_dbm: None,
        channel: None,
        band: None,
        radio_type: None,
        wifi_generation: None,
        auth: None,
        security_level: None,
        tx_rate_mbps: None,
        rx_rate_mbps: None,
    }
}

fn band_from_channel(channel: u32) -> String {
    if channel <= 14 {
        "2.4 GHz".into()
    } else if channel <= 180 {
        "5 GHz".into()
    } else {
        "6 GHz".into()
    }
}

/// Generación Wi-Fi normalizada a partir del `radio_type` crudo
/// (netsh: "802.11be", "802.11ax" …). Tendencia 2024-2026: los routers
/// Wi-Fi 7 (802.11be, banda 6 GHz) llegan al hogar y Windows 11 24H2 ya
/// reporta "802.11be" — pero el usuario no sabe qué significa.
///
/// Los marcadores exigen el prefijo "11" para no confundir "be"/"ax" con
/// subcadenas de otras palabras. Incluye 802.11bn (Wi-Fi 8, previsto
/// ~2028) para que el próximo estándar no caiga en "desconocido".
/// Devuelve etiqueta neutra al idioma para la UI, o None si no se reconoce
/// (entonces la UI muestra el valor crudo).
fn wifi_generation(radio: &str) -> Option<&'static str> {
    let low = radio.to_lowercase();
    let l = low.as_str();
    if l.contains("11bn") || l.contains("wi-fi 8") || l.contains("wifi 8") {
        Some("Wi-Fi 8 (previsto)")
    } else if l.contains("11be") || l.contains("wi-fi 7") || l.contains("wifi 7") {
        Some("Wi-Fi 7")
    } else if l.contains("11ax") || l.contains("wi-fi 6") || l.contains("wifi 6") {
        // 802.11ax cubre Wi-Fi 6 y 6E (misma generación, distinta banda).
        Some("Wi-Fi 6/6E")
    } else if l.contains("11ac") || l.contains("wi-fi 5") || l.contains("wifi 5") {
        Some("Wi-Fi 5")
    } else if l.contains("11n") || l.contains("wi-fi 4") || l.contains("wifi 4") {
        Some("Wi-Fi 4")
    } else if l.contains("11g") || l.contains("11a") || l.contains("11b") {
        Some("Wi-Fi 3 o anterior")
    } else {
        None
    }
}

/// Nivel de seguridad de la red a partir del `auth` crudo
/// (netsh: "WPA3-Personal"; airport: "wpa2-psk", "open").
/// Devuelve código estable para que el frontend lo etiquete en ES/EN:
/// "best" (WPA3) | "good" (WPA2) | "fair" (WPA v1/mixto/OWE) |
/// "weak" (WEP) | "open" (abierta). None si no se reconoce.
pub(crate) fn security_assessment(auth: &str) -> Option<&'static str> {
    let low = auth.to_lowercase();
    let l = low.as_str();
    if l.contains("wpa3") {
        // Incluye transiciones WPA2/WPA3: hay WPA3, lo mejor disponible.
        Some("best")
    } else if l.contains("wpa2") || l.contains("wpa-2") {
        Some("good")
    } else if l.contains("owe") || l.contains("wpa") {
        // WPA v1, modos mixtos sin WPA2/3, o cifrado oportunista (OWE):
        // cifrado presente pero mejorable.
        Some("fair")
    } else if l.contains("wep") || l.contains("wep-") {
        Some("weak")
    } else if l.contains("open")
        || l.contains("abiert")
        || l.contains("none")
        || l.contains("sin ")
        || l.contains("offen")
    {
        Some("open")
    } else {
        None
    }
}

/// Enriquece un WifiInfo ya parseado con generación y nivel de seguridad.
/// Se aplica en [`get_wifi_info`] para las 3 plataformas (los parsers
/// puros siguen devolviendo el struct crudo y se testean por separado).
fn enrich_wifi_info(mut info: WifiInfo) -> WifiInfo {
    if info.wifi_generation.is_none() {
        info.wifi_generation = info
            .radio_type
            .as_deref()
            .and_then(wifi_generation)
            .map(str::to_string);
    }
    if info.security_level.is_none() {
        info.security_level = info
            .auth
            .as_deref()
            .and_then(security_assessment)
            .map(str::to_string);
    }
    info
}

/// Extrae "valor" de una línea "clave : valor" (netsh/airport usan ese formato).
pub(crate) fn after_colon(line: &str) -> Option<&str> {
    let idx = line.find(':')?;
    let rest = line[idx + 1..].trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest)
    }
}

/// Primer número entero de la línea (para "Señal : 82%", "Canal : 44").
fn first_number(line: &str) -> Option<u32> {
    let mut num = String::new();
    for c in line.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else if !num.is_empty() {
            break;
        }
    }
    num.parse().ok()
}

// ────────────────────────────── Windows ────

fn parse_netsh_wifi(output: &str) -> WifiInfo {
    let mut info = empty_info();
    let mut channel_num: Option<u32> = None;

    for raw in output.lines() {
        let trimmed = raw.trim();
        let lower = trimmed.to_lowercase();

        // SSID: debe empezar por "ssid" y no por "bssid"
        if lower.trim_start().starts_with("ssid") {
            if let Some(v) = after_colon(trimmed) {
                if !v.is_empty() && info.ssid.is_none() {
                    info.ssid = Some(v.to_string());
                }
            }
            continue;
        }
        if lower.trim_start().starts_with("bssid") {
            if let Some(v) = after_colon(trimmed) {
                if info.bssid.is_none() {
                    info.bssid = Some(v.to_string());
                }
            }
            continue;
        }
        if lower.starts_with("señal") || lower.starts_with("signal") {
            if let Some(n) = first_number(after_colon(trimmed).unwrap_or("")) {
                info.signal_percent = Some(n.min(100));
            }
            continue;
        }
        if lower.starts_with("canal") || lower.starts_with("channel") {
            if let Some(n) = first_number(after_colon(trimmed).unwrap_or("")) {
                channel_num = Some(n);
            }
            continue;
        }
        if lower.starts_with("tipo de radio") || lower.starts_with("radio type") {
            if let Some(v) = after_colon(trimmed) {
                info.radio_type = Some(v.to_string());
            }
            continue;
        }
        if lower.starts_with("autenticaci") || lower.starts_with("authentication") {
            if let Some(v) = after_colon(trimmed) {
                info.auth = Some(v.to_string());
            }
            continue;
        }
        if lower.contains("velocidad de recepci") || lower.contains("receive rate") {
            if let Some(n) = first_number(after_colon(trimmed).unwrap_or("")) {
                info.rx_rate_mbps = Some(n);
            }
            continue;
        }
        if lower.contains("velocidad de transmisi") || lower.contains("transmit rate") {
            if let Some(n) = first_number(after_colon(trimmed).unwrap_or("")) {
                info.tx_rate_mbps = Some(n);
            }
            continue;
        }
    }

    if let Some(ch) = channel_num {
        info.channel = Some(ch.to_string());
        info.band = Some(band_from_channel(ch));
    }
    info.connected = info.ssid.is_some();
    info
}

// ────────────────────────────── macOS ────

const AIRPORT_BIN: &str =
    "/System/Library/PrivateFrameworks/Apple80211.framework/Versions/Current/Resources/airport";

fn parse_airport(output: &str) -> WifiInfo {
    let mut info = empty_info();
    let mut channel_num: Option<u32> = None;

    for raw in output.lines() {
        let trimmed = raw.trim_start();
        let lower = trimmed.to_lowercase();

        if lower.starts_with("agrssid:") || lower.starts_with("ssid:") {
            if let Some(v) = after_colon(trimmed) {
                if !v.is_empty() {
                    info.ssid = Some(v.to_string());
                }
            }
        } else if lower.starts_with("bssid:") {
            if let Some(v) = after_colon(trimmed) {
                info.bssid = Some(v.to_string());
            }
        } else if lower.starts_with("agrctlrssi:") || lower.starts_with("agrctrssi:") {
            if let Some(v) = after_colon(trimmed) {
                info.signal_dbm = v.parse().ok();
            }
        } else if lower.starts_with("lasttxrate:") {
            if let Some(v) = after_colon(trimmed) {
                info.tx_rate_mbps = v.parse().ok();
            }
        } else if lower.starts_with("channel:") {
            if let Some(v) = after_colon(trimmed) {
                // "116,80" → canal 116
                let ch: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = ch.parse::<u32>() {
                    channel_num = Some(n);
                }
            }
        } else if lower.starts_with("security:") {
            if let Some(v) = after_colon(trimmed) {
                info.auth = Some(v.to_string());
            }
        }
    }

    if let Some(ch) = channel_num {
        info.channel = Some(ch.to_string());
        info.band = Some(band_from_channel(ch));
    }
    info.connected = info.ssid.is_some();
    info
}

// ────────────────────────────── Linux ────

fn parse_first_interface(output: &str) -> Option<String> {
    // Salida de `iw dev`:
    // phy#0
    //         Interface wlan0
    for line in output.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Interface ") {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_iw_link(info_output: &str, dev_info: &str) -> WifiInfo {
    let mut info = empty_info();

    for raw in info_output.lines() {
        let t = raw.trim();
        let lower = t.to_lowercase();
        if lower.starts_with("ssid ") || lower.starts_with("ssid:") {
            if let Some(v) = after_colon(t).or_else(|| t.strip_prefix("SSID ").map(|s| s.trim())) {
                if !v.is_empty() {
                    info.ssid = Some(v.to_string());
                }
            }
        } else if lower.starts_with("connected to") {
            // "Connected to 1a:2b:3c:4d:5e:6f (on wlan0)"
            let bssid = t
                .strip_prefix("Connected to ")
                .unwrap_or("")
                .split_whitespace()
                .next()
                .unwrap_or("");
            if !bssid.is_empty() {
                info.bssid = Some(bssid.to_string());
            }
        } else if lower.starts_with("signal:") {
            if let Some(v) = after_colon(t) {
                let num: String = v
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '-')
                    .collect();
                info.signal_dbm = num.parse().ok();
            }
        } else if lower.starts_with("tx bitrate:") {
            if let Some(v) = after_colon(t) {
                let num: String = v
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let f: f64 = num.parse().unwrap_or(0.0);
                info.tx_rate_mbps = Some(f.round() as u32);
            }
        }
    }

    // `iw dev <iface> info` → "channel 44 (5220 MHz), width: 80 MHz"
    for raw in dev_info.lines() {
        let t = raw.trim();
        if t.starts_with("channel ") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(ch) = parts[1].parse::<u32>() {
                    info.channel = Some(ch.to_string());
                    info.band = Some(band_from_channel(ch));
                }
            }
            break;
        }
    }

    info.connected = info.ssid.is_some() || info.bssid.is_some();
    info
}

// ────────────────────────────── Contraseña Wi-Fi ────

#[derive(Serialize)]
pub struct WifiPassword {
    pub ssid: String,
    /// None si la red es abierta (sin contraseña)
    pub password: Option<String>,
}

fn parse_netsh_password(output: &str) -> Option<String> {
    for raw in output.lines() {
        let lower = raw.to_lowercase();
        // Windows en inglés: "Key Content            : mypass"
        // Windows en español: "Contenido de la clave            : mypass"
        if lower.contains("key content") || lower.contains("contenido de la clave") {
            if let Some(v) = after_colon(raw) {
                let v = v.trim();
                if !v.is_empty() {
                    // Algunos sistemas muestran "(ausente)" o "<Not present>" si no hay clave
                    let low_v = v.to_lowercase();
                    if low_v.contains("ausente") || low_v.contains("not present") || low_v == "none" {
                        return None;
                    }
                    return Some(v.to_string());
                }
                // Línea presente pero vacía → red abierta o sin permiso
                return None;
            }
        }
    }
    None
}

/// ¿La linea de autenticacion del perfil dice red abierta?
/// EN: "Authentication : Open" — ES: "Autenticacion : Abierta" (con o sin
/// tilde segun la decodificacion de la salida de consola, por eso se busca
/// el prefijo "autenticaci"). WPA2/WPA3/WEP -> false: sin clave legible el
/// caller reporta falta de permisos, nunca "red abierta".
fn netsh_authentication_is_open(content: &str) -> bool {
    for raw in content.lines() {
        let lower = raw.to_lowercase();
        if lower.contains("authentication") || lower.contains("autenticaci") {
            if let Some(v) = after_colon(raw) {
                let v = v.trim().to_lowercase();
                return v.contains("open") || v.contains("abiert") || v == "none" || v.contains("ningun");
            }
        }
    }
    false
}

fn current_ssid() -> Result<String, String> {
    let info = get_wifi_info()?;
    info.ssid
        .ok_or_else(|| "No hay ninguna red Wi-Fi conectada.".to_string())
}

#[tauri::command]
pub fn get_wifi_password() -> Result<WifiPassword, String> {
    let ssid = current_ssid()?;
    match RunningOs::detect() {
        RunningOs::Windows => {
            // netsh wlan show profile name="SSID" key=clear
            // Requiere que el perfil exista; si no es admin puede devolver vacío.
            let out = temp_path("netfix_wifi_pwd", "log");
            // SSID con comillas escapadas para netsh
            let safe_ssid = ssid.replace('"', "\"\"");
            let name_arg = format!("name=\"{}\"", safe_ssid);
            let code = run_capture_silent(
                &["netsh", "wlan", "show", "profile", &name_arg, "key=clear"],
                &out,
            );
            let content = read_output_file(&out);
            let low = content.to_lowercase();
            if low.contains("no se encontr") || low.contains("not found") || low.contains("there is no such wireless interface") {
                return Err(format!("No se encontró el perfil Wi-Fi \"{ssid}\" (¿perfil borrado?)."));
            }
            if code.is_err() {
                return Err(format!("No se pudo consultar el perfil \"{ssid}\" con netsh."));
            }
            if let Some(pwd) = parse_netsh_password(&content) {
                Ok(WifiPassword { ssid, password: Some(pwd) })
            } else {
                // Solo es "red abierta" si la AUTENTICACION lo dice. El
                // fallback anterior (sin "security" en la salida -> abierta)
                // etiquetaba redes WPA como abiertas en sistemas en
                // espanol: la linea es "Autenticacion : WPA2-Personal",
                // que no contiene ni "security" ni la (con typo) "siguridad".
                if netsh_authentication_is_open(&content) {
                    Ok(WifiPassword { ssid, password: None })
                } else if content.trim().is_empty() {
                    Err("netsh no devolvió datos. Ejecuta NetFix como administrador.".into())
                } else {
                    Err("No se pudo leer la contraseña (red con clave pero sin permiso). Ejecuta NetFix como administrador y vuelve a intentar.".into())
                }
            }
        }
        RunningOs::Macos => {
            // Intento 1: security find-generic-password -a SSID -w  (más genérico)
            // Intento 2: con servicio AirPort
            let mut last_err = String::new();
            let ssid_clone = ssid.clone();
            for args in [
                vec!["security", "find-generic-password", "-a", &ssid_clone, "-w"],
                vec!["security", "find-generic-password", "-D", "AirPort network password", "-a", &ssid_clone, "-w"],
                vec!["security", "find-generic-password", "-a", &ssid_clone, "-s", "AirPort network password", "-w"],
            ] {
                let out = temp_path("netfix_wifi_pwd", "log");
                let code = run_capture_silent(&args, &out);
                let content = read_output_file(&out);
                // security escribe la contraseña en stdout, errores en stderr (pero capturamos ambos en un archivo)
                let pwd = content.trim().to_string();
                // Si code == 0 y contenido no vacío y no es mensaje de error
                if code.is_ok() && !pwd.is_empty() && !pwd.to_lowercase().contains("could not be found") && !pwd.to_lowercase().contains("no se encontr") {
                    // pwd ya es la contraseña limpia
                    // Filtramos líneas que no son la contraseña (security a veces añade warnings)
                    let first_line = pwd.lines().next().unwrap_or("").trim();
                    if !first_line.is_empty() {
                        return Ok(WifiPassword { ssid, password: Some(first_line.to_string()) });
                    }
                }
                // Códigos de error comunes: 44 = item not found, 51 = not found, 36 = no keychain
                if code.is_ok() && pwd.is_empty() {
                    last_err = "La contraseña no está en el llavero o la red es abierta.".into();
                    continue;
                }
                last_err = pwd;
                // Si el error indica que el llavero bloqueó el acceso, no reintentes ciegamente
                if last_err.to_lowercase().contains("user cancelled") || last_err.to_lowercase().contains("auth") {
                    break;
                }
            }
            let low = last_err.to_lowercase();
            if low.contains("could not be found") || low.contains("no se encontr") || low.contains("44") || last_err.trim().is_empty() {
                // Intenta verificar si es red abierta consultando airport (auth == open)
                if let Ok(info) = get_wifi_info() {
                    if let Some(auth) = info.auth {
                        if auth.to_lowercase().contains("open") {
                            return Ok(WifiPassword { ssid, password: None });
                        }
                    }
                }
                return Err(format!("No se encontró la contraseña para \"{ssid}\" en el llavero. Si la red es abierta no tiene contraseña; si no, macOS pedirá permiso de acceso al llavero — acepta el diálogo y vuelve a intentar."));
            }
            Err(format!("No se pudo leer la contraseña: {last_err}. macOS requiere autorizar el acceso al llavero."))
        }
        RunningOs::Linux => {
            // Intento con nmcli (no requiere root si el usuario tiene permiso)
            let mut pwd: Option<String> = None;
            let mut nmcli_found = false;
            // 1) Intento directo por PSK
            {
                let out = temp_path("netfix_wifi_pwd", "log");
                let code = run_capture_silent(
                    &["nmcli", "-s", "-g", "802-11-wireless-security.psk", "connection", "show", &ssid],
                    &out,
                );
                if code.is_ok() {
                    nmcli_found = true;
                    let content = read_output_file(&out).trim().to_string();
                    if !content.is_empty() {
                        pwd = Some(content.lines().next().unwrap_or("").trim().to_string());
                    }
                }
            }
            if pwd.is_none() {
                // 2) Intento leyendo todo el perfil y buscando psk
                let out = temp_path("netfix_wifi_pwd2", "log");
                if run_capture_silent(&["nmcli", "-s", "connection", "show", &ssid], &out).is_ok() {
                    nmcli_found = true;
                    let content = read_output_file(&out);
                    for line in content.lines() {
                        let low = line.to_lowercase();
                        if low.contains("802-11-wireless-security.psk") && line.contains(':') {
                            if let Some(v) = after_colon(line) {
                                let v = v.trim();
                                if !v.is_empty() && v != "--" {
                                    pwd = Some(v.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(p) = pwd {
                if p.is_empty() || p == "--" {
                    Ok(WifiPassword { ssid, password: None })
                } else {
                    Ok(WifiPassword { ssid, password: Some(p) })
                }
            } else if nmcli_found {
                // nmcli encontrado pero sin psk → probablemente red abierta
                // Verifica si la conexión existe pero es open
                let out = temp_path("netfix_wifi_pwd3", "log");
                if run_capture_silent(&["nmcli", "-g", "802-11-wireless-security.key-mgmt", "connection", "show", &ssid], &out).is_ok() {
                    let km = read_output_file(&out).trim().to_lowercase();
                    if km.is_empty() || km == "--" || km.contains("none") {
                        return Ok(WifiPassword { ssid, password: None });
                    }
                }
                Err(format!("No se pudo leer la contraseña para \"{ssid}\" con nmcli (¿red abierta o sin permiso?). Prueba ejecutar NetFix con sudo o revisa 'nmcli connection show \"{ssid}\"'." ))
            } else {
                // nmcli no disponible, intenta leer archivo de NetworkManager (requiere root)
                let safe = ssid.replace('/', "_").replace('\\', "_");
                let path = format!("/etc/NetworkManager/system-connections/{}.nmconnection", safe);
                if std::path::Path::new(&path).exists() {
                    return Err(format!("nmcli no está disponible y el archivo {path} requiere permisos de root. Ejecuta con sudo o instala NetworkManager."));
                }
                let path2 = format!("/etc/NetworkManager/system-connections/{}.nmlog", ssid);
                let _ = path2;
                Err("nmcli no está disponible. Instala NetworkManager (nmcli) para consultar la contraseña. En Linux la clave se guarda en /etc/NetworkManager/system-connections/ y requiere root.".into())
            }
        }
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

// ────────────────────────────── Comando ────

#[tauri::command]
pub fn get_wifi_info() -> Result<WifiInfo, String> {
    match RunningOs::detect() {
        RunningOs::Windows => {
            let out = temp_path("netfix_wifi", "log");
            let code = run_capture_silent(&["netsh", "wlan", "show", "interfaces"], &out);
            let content = read_output_file(&out);
            if code.is_err() {
                return Err("netsh wlan no está disponible (¿hay adaptador Wi-Fi?).".into());
            }
            Ok(enrich_wifi_info(parse_netsh_wifi(&content)))
        }
        RunningOs::Macos => {
            if !std::path::Path::new(AIRPORT_BIN).exists() {
                return Err("La utilidad airport no está disponible en este macOS.".into());
            }
            let out = temp_path("netfix_wifi", "log");
            let code = run_capture_silent(&[AIRPORT_BIN, "-I"], &out);
            let content = read_output_file(&out);
            if code.is_err() || content.trim().is_empty() {
                return Err("No se pudo consultar el estado Wi-Fi con airport.".into());
            }
            Ok(enrich_wifi_info(parse_airport(&content)))
        }
        RunningOs::Linux => {
            let out = temp_path("netfix_iwdev", "log");
            if run_capture_silent(&["iw", "dev"], &out).is_err() {
                return Err(
                    "iw no está disponible. Instala iw (paquete iproute2) para ver el estado Wi-Fi.".into(),
                );
            }
            let iface = parse_first_interface(&read_output_file(&out));
            let iface = match iface {
                Some(i) => i,
                None => return Ok(empty_info()),
            };

            let out_link = temp_path("netfix_iwlink", "log");
            let out_info = temp_path("netfix_iwinfo", "log");
            let link = run_capture_silent(&["iw", "dev", &iface, "link"], &out_link);
            let dev = run_capture_silent(&["iw", "dev", &iface, "info"], &out_info);
            if link.is_err() && dev.is_err() {
                return Err(format!("No se pudo consultar {iface} con iw."));
            }
            let link_content = if link.is_ok() {
                read_output_file(&out_link)
            } else {
                String::new()
            };
            let info_content = if dev.is_ok() {
                read_output_file(&out_info)
            } else {
                String::new()
            };
            Ok(enrich_wifi_info(parse_iw_link(&link_content, &info_content)))
        }
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netsh_auth_open_solo_si_autenticacion_abierta() {
        // Red WPA en espanol (el caso reportado): la linea es
        // "Autenticacion : WPA2-Personal" — NO debe decir abierta.
        let wpa = "    Autenticaci\u{f3}n : WPA2-Personal\n    Cifrado : CCMP\n";
        assert!(!netsh_authentication_is_open(wpa));
        // Abierta real en espanol e ingles.
        assert!(netsh_authentication_is_open("    Autenticaci\u{f3}n : Abierta\n"));
        assert!(netsh_authentication_is_open("    Authentication : Open\n"));
        assert!(netsh_authentication_is_open("    Authentication : None\n"));
        // Sin linea de autenticacion: nunca abierta por defecto.
        assert!(!netsh_authentication_is_open("Contenido de la clave : ****\n"));
    }

    #[test]
    fn parse_netsh_spanish() {
        let out = "\
Hay 1 interfaces en el sistema:

    Nombre                   : Wi-Fi
    Descripción              : Intel(R) Wi-Fi 6 AX201 160MHz
    GUID                     : 12345678-abcd-ef01-2345-6789abcdef01
    Dirección MAC            : aa:bb:cc:dd:ee:ff
    Estado                   : Conectado
    SSID                     : MiRed_5G
    BSSID                    : 1a:2b:3c:4d:5e:6f
    Tipo de red              : Infraestructura
    Tipo de radio            : 802.11ax
    Perfil                   : MiRed_5G
    Canal                    : 44
    Velocidad de recepción (Mbps) : 1201
    Velocidad de transmisión (Mbps) : 1201
    Señal                    : 86%
    Autenticación            : WPA2-Personal";
        let info = parse_netsh_wifi(out);
        assert!(info.connected);
        assert_eq!(info.ssid.as_deref(), Some("MiRed_5G"));
        assert_eq!(info.bssid.as_deref(), Some("1a:2b:3c:4d:5e:6f"));
        assert_eq!(info.signal_percent, Some(86));
        assert_eq!(info.channel.as_deref(), Some("44"));
        assert_eq!(info.band.as_deref(), Some("5 GHz"));
        assert_eq!(info.radio_type.as_deref(), Some("802.11ax"));
        assert_eq!(info.auth.as_deref(), Some("WPA2-Personal"));
        assert_eq!(info.rx_rate_mbps, Some(1201));
        assert_eq!(info.tx_rate_mbps, Some(1201));
    }

    #[test]
    fn parse_netsh_english() {
        let out = "\
    SSID                     : HomeNet
    BSSID                    : aa:aa:aa:aa:aa:aa
    Radio type               : 802.11n
    Channel                  : 6
    Receive rate (Mbps)      : 144.4
    Transmit rate (Mbps)     : 144.4
    Signal                   : 70%
    Authentication           : WPA2-Personal";
        let info = parse_netsh_wifi(out);
        assert_eq!(info.ssid.as_deref(), Some("HomeNet"));
        assert_eq!(info.signal_percent, Some(70));
        assert_eq!(info.band.as_deref(), Some("2.4 GHz"));
    }

    #[test]
    fn parse_airport_output() {
        let out = "\
     agrCtlRSSI: -52
     agrExtRSSI: 0
    agrCtlNoise: -91
          state: running
        op mode: station
     lastTxRate: 866
        maxRate: 1300
lastAssocStatus: 0
        802.11 auth: open
          link auth: wpa2-psk
            BSSID: aa:bb:cc:dd:ee:ff
             SSID: CasaWifi
                MCS: 9
  guardInterval: 400
            channel: 116,80";
        let info = parse_airport(out);
        assert!(info.connected);
        assert_eq!(info.ssid.as_deref(), Some("CasaWifi"));
        assert_eq!(info.signal_dbm, Some(-52));
        assert_eq!(info.tx_rate_mbps, Some(866));
        assert_eq!(info.channel.as_deref(), Some("116"));
        assert_eq!(info.band.as_deref(), Some("5 GHz"));
    }

    #[test]
    fn parse_iw_output() {
        let link = "\
Connected to 1a:2b:3c:4d:5e:6f (on wlan0)
	SSID: MiWifi
	freq: 5220
	signal: -48 dBm
	tx bitrate: 866.7 MBit/s MCS 9 VHT-NSS 2";
        let dev_info = "\
Interface wlan0
	ifindex 3
	channel 44 (5220 MHz), width: 80 MHz, center1: 5210 MHz";
        let info = parse_iw_link(link, dev_info);
        assert!(info.connected);
        assert_eq!(info.ssid.as_deref(), Some("MiWifi"));
        assert_eq!(info.bssid.as_deref(), Some("1a:2b:3c:4d:5e:6f"));
        assert_eq!(info.signal_dbm, Some(-48));
        assert_eq!(info.tx_rate_mbps, Some(867));
        assert_eq!(info.channel.as_deref(), Some("44"));
        assert_eq!(info.band.as_deref(), Some("5 GHz"));
    }

    #[test]
    fn wifi_generation_mapea_estandares_y_futuro() {
        // Ola 2024-2026: Wi-Fi 7 (802.11be) en routers domésticos nuevos.
        assert_eq!(wifi_generation("802.11be"), Some("Wi-Fi 7"));
        assert_eq!(wifi_generation("802.11ax"), Some("Wi-Fi 6/6E"));
        assert_eq!(wifi_generation("802.11ac"), Some("Wi-Fi 5"));
        assert_eq!(wifi_generation("802.11n"), Some("Wi-Fi 4"));
        assert_eq!(wifi_generation("802.11g"), Some("Wi-Fi 3 o anterior"));
        // Anti-obsolescencia: 802.11bn (Wi-Fi 8, previsto ~2028) ya mapea.
        assert_eq!(wifi_generation("802.11bn"), Some("Wi-Fi 8 (previsto)"));
        // Insensible a mayúsculas y a alias "Wi-Fi N".
        assert_eq!(wifi_generation("802.11BE"), Some("Wi-Fi 7"));
        assert_eq!(wifi_generation("Wi-Fi 7"), Some("Wi-Fi 7"));
    }

    #[test]
    fn wifi_generation_no_confunde_subcadenas_ni_desconocidos() {
        // "be"/"ax" sueltos dentro de otras palabras no deben matchear.
        assert_eq!(wifi_generation("Ethernet"), None);
        assert_eq!(wifi_generation("802.11zz"), None);
        assert_eq!(wifi_generation(""), None);
        assert_eq!(wifi_generation("desconocido"), None);
    }

    #[test]
    fn security_assessment_niveles_wpa3_a_abierta() {
        assert_eq!(security_assessment("WPA3-Personal"), Some("best"));
        assert_eq!(security_assessment("WPA2/WPA3-Transitional"), Some("best"));
        assert_eq!(security_assessment("WPA2-Personal"), Some("good"));
        assert_eq!(security_assessment("wpa2-psk"), Some("good"));
        assert_eq!(security_assessment("WPA-Personal"), Some("fair"));
        assert_eq!(security_assessment("OWE"), Some("fair"));
        assert_eq!(security_assessment("WEP"), Some("weak"));
        assert_eq!(security_assessment("open"), Some("open"));
        assert_eq!(security_assessment("Abierta"), Some("open"));
        assert_eq!(security_assessment("blah"), None);
    }

    #[test]
    fn enrich_completa_generacion_y_nivel() {
        let mut info = parse_netsh_wifi(
            "    SSID                     : MiRed_7\n    Tipo de radio            : 802.11be\n    Autenticación            : WPA3-Personal\n",
        );
        assert!(info.connected);
        assert_eq!(info.wifi_generation, None, "el parser puro no enriquece");
        info = enrich_wifi_info(info);
        assert_eq!(info.wifi_generation.as_deref(), Some("Wi-Fi 7"));
        assert_eq!(info.security_level.as_deref(), Some("best"));
    }
}