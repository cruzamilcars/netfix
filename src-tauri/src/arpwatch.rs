//! Detección de ARP spoofing / anomalías de capa 2 (solo lectura).
//!
//! El envenenamiento ARP (unosuestro clasico de LAN: ettercap, bettercap)
//! deja huellas estructurales en la tabla ARP del propio equipo:
//! - La misma IP con dos MACs distintas (suplantación activa)
//! - Una MAC anunciando >=5 IPs distintas (proxy-ARP de una herramienta de
//!   interceptacion; un router legitimo anuncia 1, rara vez 2)
//! - El gateway con MAC de multicast/broadcast (tabla envenenada)
//!
//! Windows: `arp -a` (todas las interfaces) + gateway de `ipconfig`.
//! macOS/Linux: `arp -a` (formato BSD) sin chequeo de gateway por IP
//! (se omite ese check en vez de inventarlo).

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};
use crate::router_admin::parse_windows_gateway;

#[derive(Debug, Serialize)]
pub struct ArpCheck {
    /// "duplicate_ip" | "mac_fanout" | "gateway_arp"
    pub id: String,
    /// "ok" | "risk" | "unknown"
    pub status: String,
    /// Detalle tecnico corto (IPs/MACs involucradas), vacio si ok sin datos.
    pub detail: String,
}

const FANOUT_THRESHOLD: usize = 5;

#[derive(Default)]
struct ArpTables {
    by_ip: BTreeMap<String, BTreeSet<String>>,
    by_mac: BTreeMap<String, BTreeSet<String>>,
}

/// Parsea `arp -a` de Windows y BSD/Linux extrayendo pares (ip, mac).
/// - Win: "192.168.1.1  aa-bb-cc-dd-ee-ff  dynamic" (cabeceras localizadas)
/// - BSD: "? (192.168.1.1) at aa:bb:cc:dd:ee:ff [ether] on en0"
/// Ignora broadcast (ff-ff-...) y multicast (01-00-5e-...) como candidatos.
pub fn parse_arp_pairs(content: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in content.lines() {
        let normalized = line.replace('-', ":");
        let parts: Vec<&str> = normalized.split_whitespace().collect();
        // Windows (3 tokens: ip mac tipo) o BSD (buscar "(ip)" y mac con 5 ':').
        let mut found: Option<(String, String)> = None;
        for (i, tok) in parts.iter().enumerate() {
            let clean = tok.trim_matches(|c| c == '(' || c == ')');
            let is_ip = clean.parse::<std::net::Ipv4Addr>().is_ok();
            if is_ip {
                // La MAC es el siguiente token con forma de MAC.
                for cand in &parts[i + 1..] {
                    if is_mac(cand) {
                        found = Some((clean.to_string(), cand.to_uppercase()));
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
        }
        if let Some((ip, mac)) = found {
            if mac == "FF:FF:FF:FF:FF:FF" || mac.starts_with("01:00:5E") {
                continue;
            }
            out.push((ip, mac));
        }
    }
    out
}

fn is_mac(token: &str) -> bool {
    let parts: Vec<&str> = token.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn build_tables(pairs: &[(String, String)]) -> ArpTables {
    let mut tables = ArpTables::default();
    for (ip, mac) in pairs {
        tables.by_ip.entry(ip.clone()).or_default().insert(mac.clone());
        tables.by_mac.entry(mac.clone()).or_default().insert(ip.clone());
    }
    tables
}

/// Checks puros sobre los pares (ip, mac) y el gateway opcional.
pub fn arp_checks(pairs: &[(String, String)], gateway: Option<&str>) -> Vec<ArpCheck> {
    let tables = build_tables(pairs);
    let mut checks = Vec::new();

    // 1) IP duplicada: misma IP, dos MACs.
    let dup: Vec<String> = tables
        .by_ip
        .iter()
        .filter(|(_, macs)| macs.len() > 1)
        .map(|(ip, macs)| format!("{ip} ({})", macs.iter().cloned().collect::<Vec<_>>().join(", ")))
        .collect();
    checks.push(if dup.is_empty() {
        ArpCheck { id: "duplicate_ip".into(), status: "ok".into(), detail: String::new() }
    } else {
        ArpCheck { id: "duplicate_ip".into(), status: "risk".into(), detail: dup.join("; ") }
    });

    // 2) Abanico: una MAC anunciando demasiadas IPs.
    let fanout: Vec<String> = tables
        .by_mac
        .iter()
        .filter(|(_, ips)| ips.len() >= FANOUT_THRESHOLD)
        .map(|(mac, ips)| format!("{mac} anuncia {} IPs", ips.len()))
        .collect();
    checks.push(if fanout.is_empty() {
        ArpCheck { id: "mac_fanout".into(), status: "ok".into(), detail: String::new() }
    } else {
        ArpCheck { id: "mac_fanout".into(), status: "risk".into(), detail: fanout.join("; ") }
    });

    // 3) Gateway: su MAC no debe ser multicast/broadcast ni estar ausente
    // de forma sospechosa si la tabla tiene otras entradas.
    if let Some(gw) = gateway {
        match tables.by_ip.get(gw) {
            Some(macs) if macs.iter().any(|m| m.starts_with("01:00:5E") || m == "FF:FF:FF:FF:FF:FF") => {
                checks.push(ArpCheck {
                    id: "gateway_arp".into(),
                    status: "risk".into(),
                    detail: format!("{gw} con MAC de multicast/broadcast"),
                });
            }
            Some(_) => checks.push(ArpCheck {
                id: "gateway_arp".into(),
                status: "ok".into(),
                detail: String::new(),
            }),
            None => checks.push(ArpCheck {
                id: "gateway_arp".into(),
                status: "unknown".into(),
                detail: format!("{gw} sin entrada ARP"),
            }),
        }
    }
    checks
}

#[tauri::command]
pub fn arp_watch() -> Result<Vec<ArpCheck>, String> {
    let os = RunningOs::detect();
    if os == RunningOs::Other {
        return Err(tr(
            "Vigilancia ARP no disponible en este sistema.",
            "ARP watch is not available on this OS.",
        )
        .to_string());
    }
    let args: &[&str] = match os {
        RunningOs::Windows => &["arp", "-a"],
        _ => &["arp", "-a"],
    };
    let out = temp_path("netfix_arpw", "log");
    // run_capture_silent firma: ([&str], &Path) - adapter desde Vec<&str>.
    let code = run_capture_silent(args, &out);
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Err(tr(
            "No se pudo leer la tabla ARP.",
            "Could not read the ARP table.",
        )
        .to_string());
    }
    let pairs = parse_arp_pairs(&content);
    let gateway = if os == RunningOs::Windows {
        let gout = temp_path("netfix_route", "log");
        let gcode = run_capture_silent(&["ipconfig"], &gout);
        let gcontent = read_output_file(&gout);
        if gcode.is_ok() {
            parse_windows_gateway(&gcontent)
        } else {
            None
        }
    } else {
        None
    };
    Ok(arp_checks(&pairs, gateway.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn parse_arp_pairs_windows_y_bsd() {
        let win = "\
Interfaz: 192.168.100.3 --- 0x3\r
  Direcci\u{f3}n de Internet          Direcci\u{f3}n f\u{ed}sica      Tipo\r
  192.168.100.1         f4-b0-ff-6f-83-c0     din\u{e1}mico\r
  224.0.0.22            01-00-5e-00-00-16     est\u{e1}tico\r
";
        let got = parse_arp_pairs(win);
        assert_eq!(got, pairs(&[("192.168.100.1", "F4:B0:FF:6F:83:C0")]));

        let bsd = "? (192.168.1.1) at aa:bb:cc:dd:ee:ff [ether] on en0\n";
        assert_eq!(
            parse_arp_pairs(bsd),
            pairs(&[("192.168.1.1", "AA:BB:CC:DD:EE:FF")])
        );
    }

    #[test]
    fn arp_checks_duplicate_ip_riesgo() {
        let p = pairs(&[
            ("192.168.1.1", "AA:BB:CC:DD:EE:FF"),
            ("192.168.1.1", "11:22:33:44:55:66"),
            ("192.168.1.50", "B8:27:EB:44:55:66"),
        ]);
        let checks = arp_checks(&p, Some("192.168.1.1"));
        let dup = checks.iter().find(|c| c.id == "duplicate_ip").unwrap();
        assert_eq!(dup.status, "risk");
        assert!(dup.detail.contains("192.168.1.1"));
    }

    #[test]
    fn arp_checks_mac_fanout() {
        let mut p = pairs(&[("192.168.1.10", "AA:BB:CC:DD:EE:FF")]);
        for i in 11..=15 {
            p.push((format!("192.168.1.{i}"), "AA:BB:CC:DD:EE:FF".into()));
        }
        let checks = arp_checks(&p, None);
        let fan = checks.iter().find(|c| c.id == "mac_fanout").unwrap();
        assert_eq!(fan.status, "risk");
        assert!(fan.detail.contains("AA:BB:CC:DD:EE:FF"));
    }

    #[test]
    fn arp_checks_gateway_ok_y_multicast() {
        let ok = arp_checks(&pairs(&[("192.168.1.1", "AA:BB:CC:DD:EE:FF")]), Some("192.168.1.1"));
        assert_eq!(ok.iter().find(|c| c.id == "gateway_arp").unwrap().status, "ok");

        let bad = arp_checks(&pairs(&[("192.168.1.1", "01:00:5E:00:00:16")]), Some("192.168.1.1"));
        assert_eq!(bad.iter().find(|c| c.id == "gateway_arp").unwrap().status, "risk");

        let missing = arp_checks(&pairs(&[("192.168.1.50", "AA:BB:CC:DD:EE:FF")]), Some("192.168.1.1"));
        assert_eq!(missing.iter().find(|c| c.id == "gateway_arp").unwrap().status, "unknown");
    }

    #[test]
    fn arp_checks_tabla_limpia_todo_ok() {
        let p = pairs(&[
            ("192.168.1.1", "AA:BB:CC:DD:EE:FF"),
            ("192.168.1.50", "B8:27:EB:44:55:66"),
        ]);
        let checks = arp_checks(&p, Some("192.168.1.1"));
        assert!(checks.iter().all(|c| c.status == "ok"), "{checks:?}");
    }
}
