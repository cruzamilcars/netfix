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
    pub auth: Option<String>,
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
        auth: None,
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

/// Extrae "valor" de una línea "clave : valor" (netsh/airport usan ese formato).
fn after_colon(line: &str) -> Option<&str> {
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
            Ok(parse_netsh_wifi(&content))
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
            Ok(parse_airport(&content))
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
            Ok(parse_iw_link(&link_content, &info_content))
        }
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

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
}