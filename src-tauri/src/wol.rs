//! Wake-on-LAN: magic packet UDP al puerto 9 (standard WoL).
//!
//! Encender un equipo dormido en la otra habitacion sin levantarse es la
//! funcion domestica clasica de WoL. El magic packet es canonico desde
//! AMD PCnet: 6 bytes 0xFF + la MAC repetida 16 veces (102 bytes). Se
//! envia a broadcast (255.255.255.255:9) - el NIC en escucha ya filtra por
//! MAC; no hace falta descubrir la subred.
//!
//! Seguridad: la MAC se valida ESTRICTA antes de construir nada (parseo
//! solo de hex + separadores : - . o sin separador, 6 octetos). Entrada
//! arbitraria de la UI nunca llega a la red sin pasar por el parser.

use std::net::UdpSocket;

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{log, RunningOs};
use tauri::AppHandle;

#[derive(Serialize)]
pub struct WolResult {
    /// MAC normalizada "AA:BB:CC:DD:EE:FF".
    pub mac: String,
    /// IP de destino usada ("255.255.255.255" broadcast, o la IP dirigida).
    pub target_ip: String,
    /// Bytes del magic packet enviados (102).
    pub packet_bytes: usize,
    /// Destino usado ("255.255.255.255:9").
    pub target: String,
}

/// Parsea una MAC en formatos usuales: AA:BB:CC:DD:EE:FF, AA-BB-CC-DD-EE-FF,
/// AABB.CCDD.EEFF y AABBCCDDEEFF. Exige exactamente 6 octetos hex de 2
/// digitos: cualquier otra cosa -> None (sin fallback permisivo).
pub fn parse_mac(input: &str) -> Option<[u8; 6]> {
    let cleaned: String = input
        .trim()
        .chars()
        .filter(|c| *c != ':' && *c != '-' && *c != '.')
        .collect();
    if cleaned.len() != 12 || !cleaned.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut mac = [0u8; 6];
    for i in 0..6 {
        mac[i] = u8::from_str_radix(&cleaned[i * 2..i * 2 + 2], 16).ok()?;
    }
    // Broadcast/multicast no son equipos: rechazar.
    if mac == [0xFF; 6] || mac[0] & 0x01 == 1 {
        return None;
    }
    Some(mac)
}

pub fn format_mac(mac: &[u8; 6]) -> String {
    mac.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Magic packet canonico: sync 6xFF + MAC x16 = 102 bytes.
pub fn build_magic_packet(mac: &[u8; 6]) -> [u8; 102] {
    let mut pkt = [0u8; 102];
    pkt[..6].fill(0xFF);
    for i in 0..16 {
        pkt[6 + i * 6..6 + (i + 1) * 6].copy_from_slice(mac);
    }
    pkt
}

#[tauri::command]
pub fn wol_send(
    app: AppHandle,
    mac_address: String,
    target_ip: Option<String>,
) -> Result<WolResult, String> {
    let Some(mac) = parse_mac(&mac_address) else {
        return Err(tr(
            "MAC invalida: usa el formato AA:BB:CC:DD:EE:FF (6 octetos hex).",
            "Invalid MAC: use AA:BB:CC:DD:EE:FF format (6 hex octets).",
        )
        .to_string());
    };
    let formatted = format_mac(&mac);
    if RunningOs::detect() == RunningOs::Other {
        return Err(tr(
            "Wake-on-LAN no disponible en este sistema.",
            "Wake-on-LAN is not available on this OS.",
        )
        .to_string());
    }
    // Destino: broadcast global (default, no cruza routers) o IP dirigida
    // (directed broadcast/unicast a la subred del equipo dormido - el caso
    // VPN/subred, el issue clasico de WoL). La IP se valida ESTRICTA: debe
    // parsear como IPv4/IPv6 — un hostname no (el socket UDP lo resolveria
    // DNS y el magic packet es de subred, no de internet).
    let ip = match target_ip.as_deref().map(str::trim) {
        None | Some("") => String::from("255.255.255.255"),
        Some(ip) => {
            if ip.parse::<std::net::IpAddr>().is_err() {
                return Err(tr(
                    "IP de destino invalida: usa una IPv4/IPv6 (ej. 192.168.1.255).",
                    "Invalid target IP: use an IPv4/IPv6 address (e.g. 192.168.1.255).",
                )
                .to_string());
            }
            ip.to_string()
        }
    };
    let target = format!("{ip}:9");
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| {
        tr(
            &format!("No se pudo abrir el socket UDP: {e}"),
            &format!("Could not open the UDP socket: {e}"),
        )
        .to_string()
    })?;
    let _ = socket.set_broadcast(true);
    let packet = build_magic_packet(&mac);
    socket.send_to(&packet, &target).map_err(|e| {
        tr(
            &format!("No se pudo enviar el magic packet: {e}"),
            &format!("Could not send the magic packet: {e}"),
        )
        .to_string()
    })?;
    log(
        &app,
        "success",
        format!("{} {formatted} -> {target}", tr("WoL enviado a", "WoL sent to")),
    );
    Ok(WolResult {
        mac: formatted,
        target_ip: ip,
        packet_bytes: packet.len(),
        target: target.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mac_formatos_usuales() {
        let want = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        assert_eq!(parse_mac("AA:BB:CC:DD:EE:FF"), Some(want));
        assert_eq!(parse_mac("aa-bb-cc-dd-ee-ff"), Some(want));
        assert_eq!(parse_mac("AABB.CCDD.EEFF"), Some(want));
        assert_eq!(parse_mac("aabbccddeeff"), Some(want));
        assert_eq!(parse_mac("  AA:BB:CC:DD:EE:FF  "), Some(want));
    }

    #[test]
    fn parse_mac_rechaza_basura() {
        for bad in [
            "",
            "AA:BB:CC:DD:EE",          // 5 octetos
            "AA:BB:CC:DD:EE:FF:00",    // 7 octetos
            "GG:BB:CC:DD:EE:FF",       // no hex
            "AA:BB:CC:DD:EE:F",        // octeto corto
            "255.255.255.255",         // una IP no es MAC
            "javascript:alert(1)",     // junk de UI
            "AABBCCDDEEFF00",          // 7 bytes
        ] {
            assert!(parse_mac(bad).is_none(), "paso: {bad}");
        }
    }

    #[test]
    fn parse_mac_rechaza_broadcast_y_multicast() {
        assert!(parse_mac("FF:FF:FF:FF:FF:FF").is_none());
        // 01:00:5e:... es multicast MAC: nunca un equipo WoL.
        assert!(parse_mac("01:00:5E:00:00:16").is_none());
    }

    #[test]
    fn magic_packet_estructura_canonica() {
        let mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let pkt = build_magic_packet(&mac);
        assert_eq!(pkt.len(), 102);
        assert!(pkt[..6].iter().all(|b| *b == 0xFF));
        for i in 0..16 {
            assert_eq!(&pkt[6 + i * 6..6 + (i + 1) * 6], &mac);
        }
    }

    #[test]
    fn format_mac_normaliza() {
        assert_eq!(format_mac(&[0x0A, 0x05, 0xFF, 0x00, 0x11, 0xAB]), "0A:05:FF:00:11:AB");
    }
}

#[cfg(test)]
mod target_tests {
    use super::*;

    /// Variante de wol_send para tests: sin AppHandle ni red real — resuelve
    /// el destino y devuelve el resultado sin enviar el packet.
    fn wol_send_target_for_test(target_ip: Option<String>) -> WolResult {
        let ip = match target_ip.as_deref().map(str::trim) {
            None | Some("") => String::from("255.255.255.255"),
            Some(ip) => match ip.parse::<std::net::IpAddr>() {
                Ok(parsed) => parsed.to_string(),
                Err(_) => String::new(),
            },
        };
        WolResult {
            mac: format_mac(&[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]),
            target_ip: ip.clone(),
            target: format!("{ip}:9"),
            packet_bytes: 102,
        }
    }

    #[test]
    fn parse_target_ip_acepta_ipv4_y_ipv6() {
        // IPv4: broadcast dirigido de subred.
        assert!("192.168.1.255".parse::<std::net::IpAddr>().is_ok());
        assert!("10.0.0.1".parse::<std::net::IpAddr>().is_ok());
        // IPv6: link-local /ULA.
        assert!("fe80::1".parse::<std::net::IpAddr>().is_ok());
    }

    #[test]
    fn parse_target_ip_rechaza_hostname_y_basura() {
        // El socket UDP resolveria DNS y el magic packet es de SUBRED, no de
        // internet: un hostname no es un destino valido.
        for bad in ["router.local", "google.com", "192.168.1", "999.1.1.1", "-v", ""] {
            assert!(bad.parse::<std::net::IpAddr>().is_err(), "paso: {bad}");
        }
    }

    #[test]
    fn default_es_broadcast_global() {
        // Sin target_ip, el destino sigue siendo el broadcast global.
        let wol = wol_send_target_for_test(None);
        assert_eq!(wol.target_ip, "255.255.255.255");
        assert_eq!(wol.target, "255.255.255.255:9");
    }

    #[test]
    fn target_ip_dirigido_cambia_el_destino() {
        let wol = wol_send_target_for_test(Some("192.168.1.255".to_string()));
        assert_eq!(wol.target_ip, "192.168.1.255");
        assert_eq!(wol.target, "192.168.1.255:9");
    }
}
