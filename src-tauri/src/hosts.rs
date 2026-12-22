//! Auditoría del archivo hosts (solo lectura).
//!
//! El hijack por hosts es un vector clásico y silencioso: una entrada que
//! redirige un dominio sensible (bancos, updates de Windows, GitHub) a una
//! IP privada o a 127.0.0.1 secuestra la resolución sin tocar el router ni
//! el DNS. NetFix lista las entradas y marca las sospechosas:
//! - dominio sensible (sufijos conocidos) apuntando a IP privada/reservada
//! - cualquier dominio NO-sensible apuntando a 127.0.0.1/0.0.0.0 que no sea
//!   localhost (bloqueo local tipo adblock: informativo, no se marca riesgo
//!   si el dominio no es sensible)
//!
//! Nunca propone respuestas públicas "correctas" (no hay una verdad
//! universal por dominio): marca el patrón, el usuario decide.

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::RunningOs;

#[derive(Debug, Serialize)]
pub struct HostsEntry {
    pub ip: String,
    pub hostname: String,
    /// "ok" | "risk" | "local_block"
    pub status: String,
}

/// Sufijos sensibles: si aparecen en hosts apuntando a IP privada, es riesgo.
const SENSITIVE_SUFFIXES: &[&str] = &[
    "microsoft.com",
    "windowsupdate.com",
    "update.microsoft.com",
    "google.com",
    "github.com",
    "githubusercontent.com",
    "cloudflare.com",
    "amazonaws.com",
    "apple.com",
    "icloud.com",
    "paypal.com",
    "bank",
    ".gov",
    ".gob",
];

fn is_sensitive(hostname: &str) -> bool {
    let h = hostname.to_lowercase();
    SENSITIVE_SUFFIXES.iter().any(|s| h == *s || h.ends_with(&format!(".{s}")))
}

fn is_private_or_reserved(ip: &str) -> bool {
    let Some(v4) = ip.parse::<std::net::Ipv4Addr>().ok() else {
        // IPv6 router-local fc00::/8 (fc/fd), fe80::/10 link-local, ::1 loopback.
        let lower = ip.to_lowercase();
        return lower.starts_with("fe80:")
            || lower == "::1"
            || lower.starts_with("fc")
            || lower.starts_with("fd");
    };
    let o = v4.octets();
    o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || o[0] == 127
        || o[0] == 0
        || (o[0] == 169 && o[1] == 254)
}

pub fn parse_hosts(content: &str) -> Vec<HostsEntry> {
    let mut out = Vec::new();
    for raw in content.lines() {
        // Comentario completo o trailing.
        let line = match raw.split('#').next() {
            Some(l) => l.trim(),
            None => continue,
        };
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(ip) = parts.next() else { continue };
        // IP valida (v4 o v6 simpelson): contiene '.' o ':' y parsea.
        let valid_ip = ip.parse::<std::net::Ipv4Addr>().is_ok()
            || ip.parse::<std::net::Ipv6Addr>().is_ok();
        if !valid_ip {
            continue;
        }
        for host in parts {
            let hostname = host.trim().to_lowercase();
            if hostname.is_empty() {
                continue;
            }
            let loopback_block = ip == "127.0.0.1" || ip == "0.0.0.0" || ip == "::1";
            let status = if is_sensitive(&hostname) && is_private_or_reserved(ip) {
                "risk"
            } else if loopback_block && hostname != "localhost" && hostname != "broadcasthost" {
                "local_block"
            } else {
                "ok"
            };
            out.push(HostsEntry { ip: ip.to_string(), hostname, status: status.to_string() });
        }
    }
    out
}

fn hosts_path() -> String {
    match RunningOs::detect() {
        RunningOs::Windows => {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            format!(r"{root}\System32\drivers\etc\hosts")
        }
        _ => "/etc/hosts".into(),
    }
}

#[tauri::command]
pub fn hosts_audit() -> Result<Vec<HostsEntry>, String> {
    let path = hosts_path();
    let content = std::fs::read_to_string(&path).map_err(|e| {
        tr(
            &format!("No se pudo leer el archivo hosts ({e})."),
            &format!("Could not read the hosts file ({e})."),
        )
        .to_string()
    })?;
    Ok(parse_hosts(&content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hosts_ignora_comentarios_y_vacios() {
        let content = "\
# Copyright (c) 1993-2009 Microsoft Corp.\n\
127.0.0.1 localhost\n\
::1 localhost\n\
\n\
# entradas locales\n\
192.168.1.50 nas.local # NAS\n\
";
        let entries = parse_hosts(content);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.status == "ok"));
    }

    #[test]
    fn parse_hosts_detecta_hijack_sensible() {
        // Patron clasico: banco/update redirigido a IP privada.
        let content = "\
192.168.1.99 update.microsoft.com\n\
10.0.0.5 www.paypal.com\n\
127.0.0.1 github.com\n\
";
        let entries = parse_hosts(content);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.status == "risk"));
    }

    #[test]
    fn parse_hosts_bloqueo_local_no_es_riesgo() {
        // Adblock-style: dominio no sensible a 127.0.0.1 = bloqueo local.
        let entries = parse_hosts("127.0.0.1 ads.example.com\n0.0.0.0 tracker.test\n");
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.status == "local_block"));
    }

    #[test]
    fn parse_hosts_sensible_a_ip_publica_ok() {
        // Un sensible con IP publica no es el patron de hijack (puede ser
        // CDN legitima): no se marca.
        let entries = parse_hosts("93.184.216.34 example.com\n140.82.121.4 github.com\n");
        assert!(entries.iter().all(|e| e.status == "ok"), "{entries:?}");
    }

    #[test]
    fn parse_hosts_multihost_por_linea() {
        let entries = parse_hosts("1.2.3.4 a.local b.local c.local\n");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].hostname, "b.local");
    }
}
