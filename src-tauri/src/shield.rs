//! Escudo de Red Local: escaneo ARP, auditoría UPnP, perfiles DNS y estado del router.

use serde::Serialize;
use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, ps_quote, read_output_file, run_capture_silent, temp_path, RunningOs};

// ────────────────────────────── Modelos ────

#[derive(Serialize, Clone)]
pub struct DeviceInfo {
    pub ip: String,
    pub mac: String,
    pub vendor: String,
}

#[derive(Serialize, Clone)]
pub struct RouterStatus {
    pub gateway: String,
    pub model: String,
    pub latency_ms: Option<f64>,
}

#[derive(Serialize, Clone)]
pub struct DnsProfile {
    pub id: String,
    pub label_es: String,
    pub label_en: String,
    pub servers: Vec<String>,
    /// Plantilla HTTPS del proveedor (solo perfiles cifrados): Windows la
    /// registra con Set-DnsClientDohServerAddress; en Linux el mismo flag
    /// activa el equivalente nativo DoT via resolvectl dnsovertls.
    pub doh: Option<String>,
}

// ────────────────────────────── MAC Vendor ────

const MAC_VENDORS: &[(&str, &str)] = &[
    ("00:50:56", "VMware"), ("00:0C:29", "VMware"), ("00:1C:42", "Parallels"),
    ("08:00:27", "VirtualBox"), ("0A:00:27", "VirtualBox"),
    ("52:54:00", "QEMU/KVM"), ("00:16:3E", "Xen"),
    ("00:1A:2B", "Azure"), ("00:15:5D", "Hyper-V"), ("00:1D:D8", "Hyper-V"),
    ("44:38:39", "Cumulus Linux"), ("EE:EE:EE", "Ali-Cloud"),
    ("B8:27:EB", "Raspberry Pi"), ("DC:A6:32", "Raspberry Pi"), ("E4:5F:01", "Raspberry Pi"),
    ("D8:3A:DD", "Raspberry Pi"), ("2C:CF:67", "Raspberry Pi"), ("28:CD:C1", "Raspberry Pi"),
    ("00:1E:58", "D-Link"), ("1C:5F:2B", "D-Link"), ("C0:A0:BB", "D-Link"),
    ("1C:7E:E5", "D-Link"), ("F0:9F:C2", "Ubiquiti"), ("18:E8:29", "Ubiquiti"),
    ("24:A4:3C", "Ubiquiti"), ("78:8A:20", "Ubiquiti"), ("B4:FB:E4", "Ubiquiti"),
    ("04:18:0F", "Ubiquiti"), ("68:72:51", "Ubiquiti"), ("E0:63:DA", "Ubiquiti"),
    ("FC:EC:DA", "Ubiquiti"), ("80:2A:A8", "Ubiquiti"),
    ("00:90:A9", "Cisco"), ("00:1B:0D", "Cisco"), ("00:26:0B", "Cisco"),
    ("C8:00:84", "Cisco"), ("64:F6:9D", "Cisco"), ("3C:CE:73", "Cisco"),
    ("88:5A:92", "Cisco"), ("E0:2F:6D", "Cisco"), ("B0:AA:77", "Cisco"),
    ("00:08:22", "InPro"), ("34:97:F6", "ASUSTek"), ("00:1A:92", "ASUSTek"),
    ("2C:56:DC", "ASUSTek"), ("E0:3F:49", "ASUSTek"), ("4C:ED:FB", "ASUSTek"),
    ("60:45:CB", "ASUSTek"), ("AC:9E:17", "ASUSTek"), ("04:D4:C4", "ASUSTek"),
    ("24:4B:FE", "ASUSTek"), ("1C:87:2C", "ASUSTek"), ("00:25:22", "ASUSTek"),
    ("B0:6E:BF", "ASUSTek"), ("2C:FD:A1", "ASUSTek"), ("A0:36:9F", "Intel"),
    ("68:05:CA", "Intel"), ("3C:97:0E", "Intel"), ("A4:C4:94", "Intel"),
    ("04:88:E5", "Intel"), ("48:51:B7", "Intel"), ("F8:63:3F", "Intel"),
    ("44:07:0B", "Intel"), ("78:2B:46", "Intel"), ("30:E1:71", "Intel"),
    ("8C:8D:28", "Intel"), ("B4:69:2D", "Intel"), ("94:65:9C", "Intel"),
    ("DC:71:96", "Intel"), ("50:EB:F6", "Intel"), ("3C:F8:62", "Intel"),
    ("CC:D9:AC", "Intel"), ("90:61:AE", "Intel"), ("40:EC:99", "Intel"),
    ("C8:5B:76", "Intel"), ("58:96:1D", "Intel"), ("A8:6D:AA", "Intel"),
    ("00:1F:3B", "Intel"), ("E8:B1:FC", "Intel"), ("7C:5C:F8", "Intel"),
    ("4C:34:88", "Intel"), ("34:02:86", "Intel"), ("64:6E:69", "Intel"),
    ("00:24:D7", "Intel"), ("94:35:0A", "Intel"), ("28:11:A5", "Intel"),
    ("00:23:24", "Intel"), ("F4:8C:50", "Intel"), ("80:86:F2", "Intel"),
    ("00:27:0E", "Intel"), ("00:1E:65", "Intel"), ("00:26:C7", "Intel"),
    ("00:15:17", "Intel"), ("00:13:02", "Intel"), ("00:12:F0", "Intel"),
    ("00:1F:3B", "Intel"), ("00:03:47", "Intel"), ("00:12:F0", "Intel"),
    ("E8:B1:FC", "Intel"), ("7C:5C:F8", "Intel"),
    ("20:CF:E9", "Huawei"), ("48:46:FB", "Huawei"), ("00:E0:FC", "Huawei"),
    ("48:AD:08", "Huawei"), ("5C:7D:5E", "Huawei"), ("88:CF:98", "Huawei"),
    ("AC:4E:91", "Huawei"), ("CC:A2:23", "Huawei"), ("E0:19:1D", "Huawei"),
    ("34:CD:BE", "Huawei"), ("04:BD:70", "Huawei"), ("C8:51:95", "Huawei"),
    ("E4:7E:66", "Huawei"), ("24:09:95", "Huawei"), ("F4:55:9C", "Huawei"),
    ("40:4D:8E", "Huawei"), ("54:A5:1B", "Huawei"), ("4C:B1:6C", "Huawei"),
    ("58:2A:F7", "Huawei"), ("14:57:9F", "Huawei"), ("80:FB:06", "Huawei"),
    ("C0:70:09", "Huawei"), ("20:08:ED", "Huawei"), ("00:25:68", "Huawei"),
    ("00:1E:10", "Huawei"), ("38:F8:89", "Huawei"), ("84:A8:E4", "Huawei"),
    ("40:31:3C", "Huawei"), ("CC:53:B5", "Huawei"), ("70:72:3C", "Huawei"),
    ("E0:24:7F", "Huawei"), ("C4:05:28", "Huawei"), ("EC:F4:BB", "Huawei"),
    ("00:1A:10", "ZTE"), ("00:19:CB", "ZTE"), ("00:1E:73", "ZTE"),
    ("58:2A:F7", "ZTE"), ("C8:64:C7", "ZTE"), ("54:BE:F7", "ZTE"),
    ("90:D8:F3", "ZTE"), ("00:15:EB", "TP-Link"), ("50:C7:BF", "TP-Link"),
    ("14:CC:20", "TP-Link"), ("C0:06:C3", "TP-Link"), ("A4:2B:8C", "TP-Link"),
    ("60:E3:27", "TP-Link"), ("B0:BE:76", "TP-Link"), ("EC:08:6B", "TP-Link"),
    ("30:B5:C2", "TP-Link"), ("54:C8:0F", "TP-Link"), ("D8:07:B6", "TP-Link"),
    ("F4:F2:6D", "TP-Link"), ("94:D9:3C", "TP-Link"), ("E8:DE:27", "TP-Link"),
    ("34:96:72", "TP-Link"), ("90:F6:52", "TP-Link"), ("18:A6:F7", "TP-Link"),
    ("20:DC:E6", "TP-Link"), ("64:56:01", "TP-Link"), ("CC:32:E5", "TP-Link"),
    ("A8:42:A1", "TP-Link"), ("58:32:72", "Netgear"), ("C4:3D:C7", "Netgear"),
    ("A4:2B:B0", "Netgear"), ("20:0C:C8", "Netgear"), ("44:94:FC", "Netgear"),
    ("B0:7F:B9", "Netgear"), ("84:1B:5E", "Netgear"), ("08:36:C9", "Netgear"),
    ("9C:3D:CF", "Netgear"), ("6C:B0:CE", "Netgear"), ("A0:04:60", "Netgear"),
    ("4C:60:DE", "Netgear"), ("88:EF:D1", "Netgear"), ("28:C6:8E", "Netgear"),
    ("E0:91:F5", "Netgear"), ("4C:EE:2C", "Netgear"), ("B0:B9:8A", "Netgear"),
    ("CC:40:D0", "Netgear"), ("A0:21:B7", "Netgear"), ("E4:F4:C6", "Netgear"),
    ("3C:37:86", "Netgear"), ("20:E5:2A", "Netgear"), ("A0:63:91", "Netgear"),
    ("C4:04:15", "Netgear"), ("48:EE:0C", "Netgear"),
    ("00:04:5A", "Linksys"), ("00:1A:70", "Linksys"), ("00:1C:10", "Linksys"),
    ("00:21:29", "Linksys"), ("C0:56:27", "Linksys"), ("20:AA:25", "Linksys"),
    ("30:FF:F1", "Linksys"), ("54:A2:74", "Linksys"), ("C8:B3:73", "Linksys"),
    ("AC:84:C6", "Linksys"), ("B0:26:80", "Linksys"), ("2C:10:C1", "Linksys"),
    ("34:57:60", "MikroTik"), ("4C:5E:0C", "MikroTik"), ("6C:3B:6B", "MikroTik"),
    ("74:4D:28", "MikroTik"), ("B8:69:F4", "MikroTik"), ("C4:AD:34", "MikroTik"),
    ("CC:2D:E0", "MikroTik"), ("D4:01:C3", "MikroTik"), ("D4:CA:6D", "MikroTik"),
    ("E4:8D:8C", "MikroTik"), ("E8:B1:FC", "MikroTik"), ("48:8F:5A", "MikroTik"),
    ("78:9A:18", "MikroTik"), ("2C:C2:60", "MikroTik"), ("E4:AD:04", "MikroTik"),
    ("B6:9B:DF", "MikroTik"), ("4C:5E:0C", "MikroTik"),
    ("00:1D:D8", "Azure Virtual Network"), ("00:15:5D", "Hyper-V Virtual Switch"),
    ("00:50:56", "VMware Virtual Switch"),
    ("78:2B:46", "Intel Corporation"), ("A0:36:9F", "Intel Wireless"),
    ("F0:9F:C2", "Ubiquiti Networks"), ("04:4A:6C", "Raspberry Pi"),
    ("2C:CF:67", "Raspberry Pi Foundation"),
    ("B8:27:EB", "Raspberry Pi Foundation"),
    ("DC:A6:32", "Raspberry Pi Trading"),
    ("E4:5F:01", "Raspberry Pi Trading"),
    ("D8:3A:DD", "Raspberry Pi Trading"),
    ("74:DA:EA", "Realtek"), ("52:54:00", "QEMU Standard Virtual NIC"),
    ("00:16:3E", "Xen Virtual NIC"),
];

fn lookup_vendor(mac: &str) -> String {
    let prefix_upper = mac[..8].to_uppercase();
    MAC_VENDORS
        .iter()
        .find(|(p, _)| p.to_uppercase() == prefix_upper)
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| tr("Desconocido", "Unknown").to_string())
}

// ────────────────────────────── ARP Scan ────

#[tauri::command]
pub fn scan_devices(app: AppHandle) -> Result<Vec<DeviceInfo>, String> {
    log(&app, "info", tr("Escaneando dispositivos en la red...", "Scanning network devices..."));
    arp_scan_inner()
}

fn arp_scan_inner() -> Result<Vec<DeviceInfo>, String> {
    let os = RunningOs::detect();
    let (cmd, args): (&str, Vec<&str>) = match os {
        RunningOs::Windows => ("arp", vec!["-a"]),
        RunningOs::Linux | RunningOs::Macos => ("arp", vec!["-an"]),
        RunningOs::Other => return Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    };
    let out = temp_path("netfix_arp", "log");
    let mut full_args: Vec<&str> = vec![cmd];
    full_args.extend_from_slice(&args);
    let _ = run_capture_silent(&full_args.as_slice(), &out);
    let content = read_output_file(&out);
    parse_arp(&content)
}

fn parse_arp(content: &str) -> Result<Vec<DeviceInfo>, String> {
    let mut devices = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        // Cabeceras de interfaz localizadas: "Interface: ..." (EN) e
        // "Interfaz: ... --- 0x3" (ES) — se saltan por forma, no por palabra.
        if trimmed.is_empty()
            || trimmed.starts_with("---")
            || trimmed.starts_with("Interface")
            || trimmed.starts_with("Interfaz")
            || trimmed.contains("negative")
        {
            continue;
        }
        // Normalize dashes to colons for MAC comparison
        let normalized = trimmed.replace('-', ":");
        let parts: Vec<&str> = normalized.split_whitespace().collect();
        match parts.len() {
            3 => {
                // Windows: "192.168.1.1  aa-bb-cc-dd-ee-ff  dynamic|din?mico"
                // El tipo (3er token) es LOCALIZADO: no se exige keyword.
                let ip = parts[0].to_string();
                let mac = parts[1].to_string();
                // Multicast/reservado (224-255 en la primera octava) no son
                // dispositivos: la tabla arp real los trae como "estaticos".
                let first_octet: u32 = ip.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
                if mac.contains(':')
                    && ip.contains('.')
                    && mac.to_uppercase() != "FF:FF:FF:FF:FF:FF"
                    && first_octet < 224
                {
                    devices.push(DeviceInfo { ip, mac: mac.to_uppercase(), vendor: lookup_vendor(&mac) });
                }
            }
            5 if parts[2] == "dynamic" || parts[2] == "static" => {
                // Windows alt: "192.168.1.1  aa:bb:cc:dd:ee:ff  dynamic  ..."
                let ip = parts[0].to_string();
                let mac = parts[1].to_string();
                if mac.contains(':') && ip.contains('.') {
                    devices.push(DeviceInfo { ip, mac: mac.to_uppercase(), vendor: lookup_vendor(&mac) });
                }
            }
            4 => {
                // Linux: "href" "(ip)" "at" "mac" — no, that's 4 parts from the stripped line
                // Actually: "? (192.168.1.1) at aa:bb:cc:dd:ee:ff" after splitting
                // Let's look for the MAC pattern
                for i in 0..parts.len() {
                    if parts[i].contains(':') && parts[i].matches(':').count() == 5 {
                        // Found a MAC-like token
                        let mac = parts[i].to_string();
                        // Find the IP in parentheses
                        for p in &parts {
                            let clean = p.trim_matches('(').trim_matches(')');
                            if clean.contains('.') && clean.parse::<std::net::Ipv4Addr>().is_ok() {
                                devices.push(DeviceInfo { ip: clean.to_string(), mac: mac.to_uppercase(), vendor: lookup_vendor(&mac) });
                                break;
                            }
                        }
                        break;
                    }
                }
            }
            _ => {
                // Generic: try to find IP and MAC patterns
                let mut found_ip = None;
                let mut found_mac = None;
                for p in &parts {
                    let clean = p.trim_matches('(').trim_matches(')');
                    if clean.contains('.') && clean.parse::<std::net::Ipv4Addr>().is_ok() && found_ip.is_none() {
                        found_ip = Some(clean.to_string());
                    }
                    if p.contains(':') && p.matches(':').count() == 5 && found_mac.is_none() {
                        found_mac = Some(p.to_string());
                    }
                }
                if let (Some(ip), Some(mac)) = (found_ip, found_mac) {
                    devices.push(DeviceInfo { ip, mac: mac.to_uppercase(), vendor: lookup_vendor(&mac) });
                }
            }
        }
    }
    Ok(devices)
}

// ────────────────────────────── DNS Profiles ────

#[tauri::command]
pub fn dns_profiles() -> Vec<DnsProfile> {
    vec![
        DnsProfile { id: "quad9".into(), label_es: "Quad9 (9.9.9.9) — Seguro".into(), label_en: "Quad9 (9.9.9.9) — Secure".into(), servers: vec!["9.9.9.9".into(), "149.112.112.112".into()], doh: None },
        DnsProfile { id: "cloudflare_family".into(), label_es: "Cloudflare Family (1.1.1.3) — Malware".into(), label_en: "Cloudflare Family (1.1.1.3) — Malware Block".into(), servers: vec!["1.1.1.3".into(), "1.0.0.3".into()], doh: None },
        DnsProfile { id: "cloudflare".into(), label_es: "Cloudflare (1.1.1.1) — Rápido".into(), label_en: "Cloudflare (1.1.1.1) — Fast".into(), servers: vec!["1.1.1.1".into(), "1.0.0.1".into()], doh: None },
        DnsProfile { id: "google".into(), label_es: "Google (8.8.8.8) — General".into(), label_en: "Google (8.8.8.8) — General".into(), servers: vec!["8.8.8.8".into(), "8.8.4.4".into()], doh: None },
        DnsProfile { id: "opendns".into(), label_es: "OpenDNS (208.67.222.222) — Familia".into(), label_en: "OpenDNS (208.67.222.222) — Family".into(), servers: vec!["208.67.222.222".into(), "208.67.220.220".into()], doh: None },
        // Tendencia 2024-2026: DNS con bloqueo de anuncios/tracking y sin
        // registros. AdGuard publica sus IPs (94.140.14.14/15); Mullvad
        // publica 194.242.2.2/193.138.218.74 (mullvad.net/help/dns).
        DnsProfile { id: "adguard".into(), label_es: "AdGuard (94.140.14.14) — Sin anuncios".into(), label_en: "AdGuard (94.140.14.14) — Ad Blocking".into(), servers: vec!["94.140.14.14".into(), "94.140.15.15".into()], doh: None },
        DnsProfile { id: "adguard_family".into(), label_es: "AdGuard Family (94.140.14.15) — Familia".into(), label_en: "AdGuard Family (94.140.14.15) — Family".into(), servers: vec!["94.140.14.15".into(), "94.140.15.16".into()], doh: None },
        DnsProfile { id: "mullvad".into(), label_es: "Mullvad (194.242.2.2) — Privado".into(), label_en: "Mullvad (194.242.2.2) — Private".into(), servers: vec!["194.242.2.2".into(), "193.138.218.74".into()], doh: None },
        // Tendencia 2025-2026: DNS cifrado de extremo a extremo. Windows
        // registra la plantilla HTTPS del proveedor (DoH); en Linux el mismo
        // flag activa DoT (resolvectl dnsovertls), el cifrado nativo de
        // systemd-resolved sobre el mismo IP, sin fallback a UDP plaintext.
        DnsProfile { id: "cloudflare_doh".into(), label_es: "Cloudflare (1.1.1.1) — DoH cifrado".into(), label_en: "Cloudflare (1.1.1.1) — Encrypted DoH".into(), servers: vec!["1.1.1.1".into(), "1.0.0.1".into()], doh: Some("https://cloudflare-dns.com/dns-query".into()) },
        DnsProfile { id: "quad9_doh".into(), label_es: "Quad9 (9.9.9.9) — DoH seguro".into(), label_en: "Quad9 (9.9.9.9) — Secure DoH".into(), servers: vec!["9.9.9.9".into(), "149.112.112.112".into()], doh: Some("https://dns.quad9.net/dns-query".into()) },
        DnsProfile { id: "google_doh".into(), label_es: "Google (8.8.8.8) — DoH".into(), label_en: "Google (8.8.8.8) — DoH".into(), servers: vec!["8.8.8.8".into(), "8.8.4.4".into()], doh: Some("https://dns.google/dns-query".into()) },
        DnsProfile { id: "restore".into(), label_es: "Restaurar DHCP (automático)".into(), label_en: "Restore DHCP (automatic)".into(), servers: vec![], doh: None },
    ]
}

/// Validador puro de IP literal v4 (sin resolver: solo forma `a.b.c.d`,
/// 4 octetos 0-255). Blindaje anti-obsolescencia: cualquier perfil futuro
/// con IP malformada lo rechaza el test `dns_profiles_sin_deriva`.
/// Solo vive en builds de test para no añadir peso al binario.
#[cfg(test)]
fn is_valid_ipv4_server(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    for p in parts {
        if p.is_empty() || p.len() > 3 {
            return false;
        }
        if !p.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        // Sin ceros a la izquierda ambiguos ("01") salvo el propio "0".
        if p.len() > 1 && p.starts_with('0') {
            return false;
        }
        match p.parse::<u8>() {
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    true
}

#[tauri::command]
pub fn apply_dns_profile(app: AppHandle, profile_id: String) -> Result<String, String> {
    let profiles = dns_profiles();
    let profile = profiles.iter().find(|p| p.id == profile_id)
        .ok_or_else(|| format!("{}", tr("Perfil DNS no encontrado", "DNS profile not found")))?;

    let os = RunningOs::detect();
    match os {
        RunningOs::Windows => apply_dns_windows(&app, &profile.servers, &profile_id, profile.doh.as_deref()),
        RunningOs::Linux => apply_dns_linux(&app, &profile.servers, &profile_id, profile.doh.as_deref()),
        RunningOs::Macos => apply_dns_macos(&app, &profile.servers, &profile_id, profile.doh.as_deref()),
        RunningOs::Other => Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    }
}

fn apply_dns_windows(app: &AppHandle, servers: &[String], profile_id: &str, doh: Option<&str>) -> Result<String, String> {
    let iface = windows_iface_name().ok_or_else(|| {
        let msg = tr("No se detectó interfaz de red activa", "No active network interface detected");
        log(app, "error", msg);
        msg.to_string()
    })?;
    log(app, "info", format!("{}: {iface}", tr("Interfaz detectada", "Detected interface")));

    if profile_id == "restore" {
        let out = temp_path("netfix_dns", "log");
        run_capture_silent(&["netsh", "interface", "ip", "set", "dns", &iface, "source=dhcp"].as_slice(), &out);
        log(app, "success", tr("DNS restaurado a DHCP", "DNS restored to DHCP"));
        return Ok(tr("DNS restaurado a DHCP (automático)", "DNS restored to DHCP (automatic)").into());
    }

    let primary = servers.first().ok_or_else(|| tr("Perfil sin servidores DNS", "Profile has no DNS servers"))?;
    let secondary = servers.get(1);

    let out = temp_path("netfix_dns", "log");
    run_capture_silent(&["netsh", "interface", "ip", "set", "dns", &iface, "static", primary].as_slice(), &out);
    if let Some(sec) = secondary {
        let out2 = temp_path("netfix_dns_add", "log");
        run_capture_silent(&["netsh", "interface", "ip", "add", "dns", &iface, sec, "index=2"].as_slice(), &out2);
    }
    let mut message = format!("{} {primary}", tr("DNS aplicado:", "DNS applied:"));
    if let Some(template) = doh {
        message = format!("{message} · {}", apply_doh_windows(app, primary, template));
    }
    log(app, "success", format!("{} {profile_id}", tr("Perfil DNS aplicado:", "DNS profile applied:")));
    Ok(message)
}

/// Registra la plantilla DoH del proveedor para este servidor: Windows
/// resuelve por HTTPS con AutoUpgrade y sin fallback a UDP plaintext
/// (AllowFallbackToUdp=false) - cifrado real, no "best effort". Requiere
/// administrador; si falta elevación o el cmdlet no existe (Win10 <1809)
/// se reporta honestamente en vez de fingir éxito.
fn apply_doh_windows(app: &AppHandle, server: &str, template: &str) -> String {
    if !crate::admin::is_admin() {
        let msg = tr(
            "DoH no activado: ejecuta NetFix como administrador",
            "DoH not activated: run NetFix as administrator",
        );
        log(app, "warn", msg);
        return msg.to_string();
    }
    let ps = format!(
        "Set-DnsClientDohServerAddress -ServerAddress {} -DohTemplate {} \
         -AllowFallbackToUdp $false -AutoUpgrade $true",
        ps_quote(server),
        ps_quote(template)
    );
    let out = temp_path("netfix_dns_doh", "log");
    match run_capture_silent(&["powershell", "-NoProfile", "-Command", &ps].as_slice(), &out) {
        Ok(0) => {
            log(app, "success", tr("DoH activado", "DoH enabled"));
            tr("DoH activado", "DoH enabled").to_string()
        }
        other => {
            let detail = match other {
                Ok(code) => format!("exit {code}"),
                Err(e) => e,
            };
            log(app, "error", format!("DoH no activado: {detail}"));
            tr(
                "DoH no activado (sin elevación o cmdlet no disponible)",
                "DoH not activated (no elevation or cmdlet unavailable)",
            )
            .to_string()
        }
    }
}

fn apply_dns_linux(app: &AppHandle, servers: &[String], profile_id: &str, doh: Option<&str>) -> Result<String, String> {
    let iface = linux_iface_name().ok_or_else(|| {
        let msg = tr("No se detectó interfaz de red activa", "No active network interface detected");
        log(app, "error", msg);
        msg.to_string()
    })?;

    if profile_id == "restore" {
        let out = temp_path("netfix_dns", "log");
        // revert deshace también dnsovertls (documentado en resolvectl(1)).
        run_capture_silent(&["resolvectl", "revert", &iface].as_slice(), &out);
        log(app, "success", tr("DNS restaurado a DHCP", "DNS restored to DHCP"));
        return Ok(tr("DNS restaurado a DHCP (automático)", "DNS restored to DHCP (automatic)").into());
    }

    let primary = servers.first().ok_or_else(|| tr("Perfil sin servidores DNS", "Profile has no DNS servers"))?;
    let all_servers = servers.join(" ");
    let out = temp_path("netfix_dns", "log");
    run_capture_silent(&["resolvectl", "dns", &iface, &all_servers].as_slice(), &out);
    let mut message = format!("{} {primary}", tr("DNS aplicado:", "DNS applied:"));
    if doh.is_some() {
        // systemd-resolved no implementa DoH; su cifrado nativo es DoT sobre
        // el mismo IP (resolvectl dnsovertls <LINK> <MODE>, resolvectl(1)).
        // "yes" = estricto: si el servidor no soporta TLS, falla en claro
        // en vez de caer silencioso a UDP plaintext.
        let out = temp_path("netfix_dns_dot", "log");
        match run_capture_silent(&["resolvectl", "dnsovertls", &iface, "yes"].as_slice(), &out) {
            Ok(0) => message = format!("{message} · {}", tr("DoT activado", "DoT enabled")),
            other => {
                let detail = match other {
                    Ok(code) => format!("exit {code}"),
                    Err(e) => e,
                };
                log(app, "warn", format!("DoT no activado: {detail}"));
                message = format!(
                    "{message} · {}",
                    tr("DoT no activado (systemd-resolved no disponible)", "DoT not activated (systemd-resolved unavailable)")
                );
            }
        }
    }
    log(app, "success", format!("{} {profile_id}", tr("Perfil DNS aplicado:", "DNS profile applied:")));
    Ok(message)
}

fn apply_dns_macos(app: &AppHandle, servers: &[String], _profile_id: &str, doh: Option<&str>) -> Result<String, String> {
    let iface = macos_active_iface().ok_or_else(|| {
        let msg = tr("No se detectó interfaz de red activa", "No active network interface detected");
        log(app, "error", msg);
        msg.to_string()
    })?;
    let out = temp_path("netfix_dns", "log");
    // Restaurar en macOS = volver a DHCP: networksetup exige la palabra
    // literal "Empty" (documentado en `man networksetup`); pasar "" falla.
    let dns_args: Vec<&str> = if servers.is_empty() {
        vec!["Empty"]
    } else {
        servers.iter().map(|s| s.as_str()).collect()
    };
    let mut cmd: Vec<&str> = vec!["networksetup", "-setdnsservers", &iface];
    cmd.extend_from_slice(&dns_args);
    run_capture_silent(&cmd, &out);
    log(app, "success", format!("{} {iface}", tr("DNS aplicado en", "DNS applied on")));
    let mut message = format!("{} {iface}", tr("DNS aplicado en", "DNS applied on"));
    if doh.is_some() {
        // networksetup no expone DoH/DoT: en macOS el cifrado se activa en
        // Ajustes del Sistema > Red > DNS. Se dice en vez de fingirlo.
        message = format!(
            "{message} · {}",
            tr(
                "DoH: actívalo en Ajustes del Sistema > Red > DNS",
                "DoH: enable it in System Settings > Network > DNS"
            )
        );
    }
    Ok(message)
}

fn windows_iface_name() -> Option<String> {
    let out = temp_path("netfix_ipcfg", "log");
    let _ = run_capture_silent(&["ipconfig"].as_slice(), &out);
    let content = read_output_file(&out);
    windows_iface_from_ipconfig(&content)
}

/// Cabecera de adaptador en `ipconfig` (ambos idiomas):
/// "Wireless LAN adapter Wi-Fi:" / "Adaptador de LAN inalámbrica Wi-Fi:".
/// Las líneas de valores siempre llevan puntos ("... . . . : valor"), así que
/// una línea que termina en ':' y no tiene puntos es una cabecera.
fn is_ipconfig_iface_header(trimmed: &str) -> bool {
    trimmed.ends_with(':') && !trimmed.contains('.') && trimmed.len() < 100
}

fn windows_iface_from_ipconfig(content: &str) -> Option<String> {
    let mut current_iface = String::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if is_ipconfig_iface_header(trimmed) {
            current_iface = trimmed.trim_end_matches(':').trim().to_string();
            continue;
        }
        // ES: "Dirección IPv4 . . . : 192.168.1.100" · EN: "IPv4 Address . . . : 192.168.1.100"
        let low = trimmed.to_lowercase();
        let is_ipv4 = low.contains("ipv4")
            && (low.contains("direcci") || low.contains("address"));
        if is_ipv4 && trimmed.contains('.') && trimmed.contains(':') && !current_iface.is_empty() {
            return Some(current_iface.clone());
        }
    }
    None
}

fn linux_iface_name() -> Option<String> {
    let out = temp_path("netfix_iproute", "log");
    let _ = run_capture_silent(&["ip", "route", "show", "default"].as_slice(), &out);
    let content = read_output_file(&out);
    for line in content.lines() {
        if let Some(pos) = line.find("dev ") {
            let rest = &line[pos + 4..];
            if let Some(iface) = rest.split_whitespace().next() {
                return Some(iface.to_string());
            }
        }
    }
    None
}

fn macos_active_iface() -> Option<String> {
    let out = temp_path("netfix_networksetup", "log");
    let _ = run_capture_silent(&["networksetup", "-listallnetworkservices"].as_slice(), &out);
    let content = read_output_file(&out);
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') || trimmed.starts_with('-') {
            continue;
        }
        let out2 = temp_path("netfix_dns_info", "log");
        let _ = run_capture_silent(&["networksetup", "-getdnsservers", trimmed].as_slice(), &out2);
        let info = read_output_file(&out2);
        if !info.contains("There aren't any DNS Servers") && info.contains('.') {
            return Some(trimmed.to_string());
        }
    }
    None
}

// ────────────────────────────── Router Status ────

// ══════════════════════════════════════════ DNS efectivo ══════════════════════════════════════════

/// Servidores DNS realmente configurados en el sistema (no los del perfil
/// teórico). Responde la pregunta #1 después de aplicar un perfil: ¿se
/// aplicó de verdad, o quedó el DNS del router?
/// - Windows: `netsh interface ip show dns` (salida localizada; se extraen
///   tokens con forma de IP, no palabras clave).
/// - macOS: `scutil --dns` (líneas `nameserver[N] : IP`).
/// - Linux: `resolvectl dns` o /etc/resolv.conf como fallback.
#[tauri::command]
pub fn current_dns_servers() -> Result<Vec<String>, String> {
    match RunningOs::detect() {
        RunningOs::Windows => {
            let out = temp_path("netfix_dnscfg", "log");
            let code = run_capture_silent(&["netsh", "interface", "ip", "show", "dns"], &out);
            let content = read_output_file(&out);
            if code.is_err() && content.trim().is_empty() {
                return Err(tr(
                    "No se pudo consultar el DNS configurado.",
                    "Could not query configured DNS.",
                )
                .to_string());
            }
            Ok(parse_netsh_dns(&content))
        }
        RunningOs::Macos => {
            let out = temp_path("netfix_scutil", "log");
            let code = run_capture_silent(&["scutil", "--dns"], &out);
            let content = read_output_file(&out);
            if code.is_err() || content.trim().is_empty() {
                return Err(tr(
                    "No se pudo consultar scutil --dns.",
                    "Could not query scutil --dns.",
                )
                .to_string());
            }
            Ok(parse_scutil_dns(&content))
        }
        RunningOs::Linux => {
            let out = temp_path("netfix_resolvectl", "log");
            let code = run_capture_silent(&["resolvectl", "dns"], &out);
            let content = read_output_file(&out);
            let servers = if code.is_ok() && !content.trim().is_empty() {
                parse_resolvectl_dns(&content)
            } else {
                parse_resolv_conf(
                    &std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default(),
                )
            };
            if servers.is_empty() {
                return Err(tr(
                    "No se detectaron servidores DNS configurados.",
                    "No configured DNS servers detected.",
                )
                .to_string());
            }
            Ok(servers)
        }
        _ => Err(tr(
            "DNS efectivo no disponible en este sistema.",
            "Effective DNS is not available on this OS.",
        )
        .to_string()),
    }
}

/// Extrae tokens con forma de IPv4 de una línea (el separador visual de
/// netsh varía por locale; la forma de la IP no).
fn ipv4_token(line: &str) -> Option<String> {
    for token in line.split_whitespace() {
        let t = token.trim_end_matches(|c| c == ',' || c == ';');
        let parts: Vec<&str> = t.split('.').collect();
        if parts.len() == 4
            && parts
                .iter()
                .all(|o| !o.is_empty() && o.len() <= 3 && o.bytes().all(|b| b.is_ascii_digit()))
            && parts
                .iter()
                .all(|o| o.parse::<u16>().map(|v| v <= 255).unwrap_or(false))
        {
            return Some(t.to_string());
        }
    }
    None
}

/// Token con forma de IPv6 (contiene ':' con hex) — para scutil/resolvectl.
fn ipv6_token(line: &str) -> Option<String> {
    for token in line.split_whitespace() {
        let t = token.trim_end_matches(|c| c == ',' || c == ';');
        if t.contains(':')
            && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b':')
            && t.contains(|c: char| c.is_ascii_hexdigit())
        {
            return Some(t.to_string());
        }
    }
    None
}

/// netsh localizado: "Servidores DNS . . . : 1.1.1.1" /
/// "DNS Servers . . . : 8.8.8.8". Dedup conservando el primer orden.
pub fn parse_netsh_dns(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(ip) = ipv4_token(line) {
            if !out.contains(&ip) {
                out.push(ip);
            }
        }
    }
    out
}

/// scutil --dns: `nameserver[0] : 2001:4860:4860::8888` / `: 8.8.8.8`.
pub fn parse_scutil_dns(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in content.lines() {
        let l = line.trim();
        if !l.starts_with("nameserver") {
            continue;
        }
        let ip = ipv4_token(l).or_else(|| ipv6_token(l));
        if let Some(ip) = ip {
            if !out.contains(&ip) {
                out.push(ip);
            }
        }
    }
    out
}

/// resolvectl dns: `Global: 8.8.8.8 ...` / `enp3s0: 1.1.1.1 9.9.9.9`.
pub fn parse_resolvectl_dns(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in content.lines() {
        let Some(idx) = line.find(':') else { continue };
        let after = &line[idx + 1..];
        for token in after.split_whitespace() {
            let t = token.trim_end_matches(|c| c == ',' || c == ';');
            let parts: Vec<&str> = t.split('.').collect();
            if parts.len() == 4
                && parts.iter().all(|o| {
                    !o.is_empty()
                        && o.len() <= 3
                        && o.bytes().all(|b| b.is_ascii_digit())
                        && o.parse::<u16>().map(|v| v <= 255).unwrap_or(false)
                })
                && !out.contains(&t.to_string())
            {
                out.push(t.to_string());
            }
        }
    }
    out
}

/// /etc/resolv.conf fallback (Linux minimal).
pub fn parse_resolv_conf(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in content.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("nameserver") {
            let ip = rest.trim();
            if !ip.is_empty() && !out.contains(&ip.to_string()) {
                out.push(ip.to_string());
            }
        }
    }
    out
}

#[tauri::command]
pub fn router_status(app: AppHandle) -> Result<RouterStatus, String> {
    let os = RunningOs::detect();
    let gateway = match os {
        RunningOs::Windows => windows_gateway()?,
        RunningOs::Linux | RunningOs::Macos => unix_gateway()?,
        RunningOs::Other => return Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    };

    let model = detect_router_model(&app, &gateway);
    let latency_ms = ping_latency(&app, &gateway);

    Ok(RouterStatus { gateway, model, latency_ms })
}

fn windows_gateway() -> Result<String, String> {
    let out = temp_path("netfix_route", "log");
    let _ = run_capture_silent(&["ipconfig"].as_slice(), &out);
    let content = read_output_file(&out);
    windows_gateway_from_ipconfig(&content)
        .ok_or_else(|| tr("No se detectó gateway predeterminado", "No default gateway detected").into())
}

/// Extrae el primer gateway con valor de la salida de `ipconfig`.
/// ES: "Puerta de enlace predeterminada . . . : 192.168.1.1"
/// EN: "Default Gateway . . . . . . . . . . . : 192.168.1.1"
fn windows_gateway_from_ipconfig(content: &str) -> Option<String> {
    for line in content.lines() {
        let low = line.to_lowercase();
        if low.contains("default gateway") || low.contains("puerta de enlace") {
            if let Some(ip) = line.split(':').last().map(|s| s.trim()) {
                if !ip.is_empty() && ip.contains('.') {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

fn unix_gateway() -> Result<String, String> {
    let out = temp_path("netfix_route", "log");
    let _ = run_capture_silent(&["ip", "route", "show", "default"].as_slice(), &out);
    let content = read_output_file(&out);
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("default") {
            if let Some(pos) = rest.find("via ") {
                let after_via = &rest[pos + 4..];
                if let Some(gw) = after_via.split_whitespace().next() {
                    return Ok(gw.to_string());
                }
            }
        }
    }
    Err(tr("No se detectó gateway predeterminado", "No default gateway detected").into())
}

fn detect_router_model(app: &AppHandle, gateway: &str) -> String {
    let url = format!("http://{gateway}:49000/tr64desc.xml");
    let out = temp_path("netfix_upnp_desc", "log");
    let code = run_capture_silent(&["curl", "-s", "-m", "3", "-o", &out.to_str().unwrap_or(""), &url].as_slice(), &out);
    if code.is_ok() && code.unwrap_or(1) == 0 {
        let content = read_output_file(&out);
        if let Some(friendly) = extract_xml_tag(&content, "friendlyName") {
            log(app, "info", format!("{}: {friendly}", tr("Router detectado", "Router detected")));
            return friendly;
        }
        if let Some(model) = extract_xml_tag(&content, "modelName") {
            return model;
        }
    }
    tr("Router genérico", "Generic router").to_string()
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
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

fn ping_latency(app: &AppHandle, gateway: &str) -> Option<f64> {
    let out = temp_path("netfix_gw_ping", "log");
    let os = RunningOs::detect();
    let args = match os {
        RunningOs::Windows => vec!["ping", "-n", "3", gateway],
        RunningOs::Linux | RunningOs::Macos => vec!["ping", "-c", "3", gateway],
        _ => vec!["ping", "-c", "3", gateway],
    };
    let refs: Vec<&str> = args.iter().map(|s| s.as_ref()).collect();
    let _ = run_capture_silent(&refs.as_slice(), &out);
    let content = read_output_file(&out);
    log(app, "info", format!("{}: {gateway} ({})", tr("Latencia del gateway", "Gateway latency"), tr("3 pings", "3 pings")));
    parse_avg_ping(&content, os == RunningOs::Windows)
}

fn parse_avg_ping(content: &str, is_windows: bool) -> Option<f64> {
    for line in content.lines() {
        let t = line.trim();
        if is_windows {
            // La línea real es "Mínimo = 8ms, Máximo = 12ms, Media = 10ms" (ES)
            // o "Minimum = 8ms, Maximum = 12ms, Average = 10ms" (EN):
            // el valor va al final, no al inicio (strip_prefix nunca matcheaba).
            let low = t.to_lowercase();
            for marker in ["media = ", "average = "] {
                if let Some(pos) = low.find(marker) {
                    let rest = &low[pos + marker.len()..];
                    let num: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
                        .collect();
                    if !num.is_empty() {
                        if let Ok(v) = num.replace(',', ".").parse::<f64>() {
                            return Some(v);
                        }
                    }
                }
            }
            continue;
        }
        if !t.contains("rtt min/avg/max/mdev") {
            continue;
        }
        if let Some(equals_pos) = t.find('=') {
            let after = &t[equals_pos + 1..];
            let parts: Vec<&str> = after.split('/').collect();
            if parts.len() >= 2 {
                return parts[1].trim().parse::<f64>().ok();
            }
        }
    }
    None
}

// ────────────────────────────── UPnP Port Mappings ────

#[derive(Serialize, Clone)]
pub struct PortMapping {
    pub external_port: u16,
    pub protocol: String,
    pub internal_ip: String,
    pub internal_port: u16,
    pub description: String,
}

#[tauri::command]
pub fn upnp_list_port_mappings(app: AppHandle) -> Result<Vec<PortMapping>, String> {
    let gateway = detect_gateway_ip(&app)?;
    let control_url = discover_igd_control_url(&app, &gateway)?;
    soap_get_port_mappings(&app, &gateway, &control_url)
}

// validate_protocol: UPnP IGD solo define TCP/UDP. El valor viaja al
// cuerpo SOAP del router; aceptar cualquier string seria inyeccion XML
// (cerrar el tag e insertar elementos/acciones extra), la misma familia
// que el xml_escape de #11: una entrada controlada por un dispositivo en
// la LAN no debe alterar la config del router. Whitelist estricta con
// normalizacion a mayusculas; cualquier otra cosa -> error honesto.
fn validate_protocol(p: &str) -> Result<String, String> {
    match p.trim().to_ascii_uppercase().as_str() {
        "TCP" => Ok("TCP".into()),
        "UDP" => Ok("UDP".into()),
        _ => Err(tr(
            "Protocolo invalido: use TCP o UDP",
            "Invalid protocol: use TCP or UDP",
        )
        .into()),
    }
}

#[tauri::command]
pub fn upnp_delete_port_mapping(app: AppHandle, external_port: u16, protocol: String) -> Result<String, String> {
    // Whitelist ANTES de construir el body SOAP: sin esto el protocol
    // llegaba crudo a <NewProtocol>{protocol}</NewProtocol> (CWE-91).
    let protocol = validate_protocol(&protocol)?;
    let gateway = detect_gateway_ip(&app)?;
    let control_url = discover_igd_control_url(&app, &gateway)?;
    let args = format!("<NewRemoteHost></NewRemoteHost><NewExternalPort>{external_port}</NewExternalPort><NewProtocol>{protocol}</NewProtocol>");
    soap_action(&app, &gateway, &control_url, "DeletePortMapping", &args)?;
    log(&app, "success", format!("{} {external_port}/{protocol}", tr("Mapeo eliminado:", "Mapping removed:")));
    Ok(format!("{} {external_port}/{protocol}", tr("Mapeo eliminado:", "Mapping removed:")))
}

fn detect_gateway_ip(app: &AppHandle) -> Result<String, String> {
    let os = RunningOs::detect();
    let gw = match os {
        RunningOs::Windows => windows_gateway()?,
        RunningOs::Linux | RunningOs::Macos => unix_gateway()?,
        _ => return Err(tr("Gateway no detectado", "Gateway not detected").into()),
    };
    log(app, "info", format!("{}: {gw}", tr("Gateway detectado", "Gateway detected")));
    Ok(gw)
}

fn discover_igd_control_url(app: &AppHandle, gateway: &str) -> Result<String, String> {
    log(app, "info", tr("Buscando dispositivo IGD vía SSDP...", "Discovering IGD via SSDP..."));

    let url = format!("http://{gateway}:49000/tr64desc.xml");
    let out = temp_path("netfix_upnp_desc", "log");
    let code = run_capture_silent(&["curl", "-s", "-m", "3", &url].as_slice(), &out);
    if code.is_ok() && code.unwrap_or(1) == 0 {
        let content = read_output_file(&out);
        if let Some(ctrl) = extract_control_url(&content, "WANIPConnection") {
            log(app, "info", format!("{}: {ctrl}", tr("Control URL encontrado", "Control URL found")));
            return Ok(ctrl);
        }
        if let Some(ctrl) = extract_control_url(&content, "WANPPPConnection") {
            log(app, "info", format!("{}: {ctrl}", tr("Control URL encontrado", "Control URL found")));
            return Ok(ctrl);
        }
    }

    Err(tr("No se encontró un punto de control UPnP válido en el router", "No valid UPnP control point found on router").into())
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

fn soap_get_port_mappings(app: &AppHandle, gateway: &str, control_url: &str) -> Result<Vec<PortMapping>, String> {
    let mut mappings = Vec::new();
    for i in 0..100 {
        let args = format!("<NewPortMappingIndex>{i}</NewPortMappingIndex>");
        match soap_action(app, gateway, control_url, "GetGenericPortMappingEntry", &args) {
            Ok(body) => {
                if let Some(ext_port) = extract_xml_tag(&body, "NewExternalPort") {
                    let proto = extract_xml_tag(&body, "NewProtocol").unwrap_or_default();
                    let int_ip = extract_xml_tag(&body, "NewInternalClient").unwrap_or_default();
                    let int_port = extract_xml_tag(&body, "NewInternalPort").unwrap_or_default();
                    let desc = extract_xml_tag(&body, "NewPortMappingDescription").unwrap_or_default();
                    if ext_port.parse::<u16>().is_ok() {
                        mappings.push(PortMapping {
                            external_port: ext_port.parse().unwrap_or(0),
                            protocol: proto,
                            internal_ip: int_ip,
                            internal_port: int_port.parse().unwrap_or(0),
                            description: desc,
                        });
                    }
                } else {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    log(app, "info", format!("{}: {}", tr("Mapeos UPnP encontrados", "UPnP mappings found"), mappings.len()));
    Ok(mappings)
}

fn soap_action(app: &AppHandle, gateway: &str, control_url: &str, action: &str, args: &str) -> Result<String, String> {
    let url = format!("http://{gateway}:49000{control_url}");
    let soap_body = format!(
        r#"<?xml version="1.0"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:{action} xmlns:u="urn:schemas-upnp-org:service:WANIPConnection:1">
      {args}
    </u:{action}>
  </s:Body>
</s:Envelope>"#
    );
    let body_file = temp_path("netfix_upnp_body", "xml");
    std::fs::write(&body_file, &soap_body).map_err(|e| e.to_string())?;
    let out = temp_path("netfix_upnp_soap", "log");
    let code = run_capture_silent(&[
        "curl", "-s", "-m", "5",
        "-H", "Content-Type: text/xml; charset=\"utf-8\"",
        "-H", &format!("SOAPAction: \"urn:schemas-upnp-org:service:WANIPConnection:1#{action}\""),
        "-d", &body_file.display().to_string(),
        &url,
    ].as_slice(), &out);
    let exit_code = code.unwrap_or(1);
    let body = read_output_file(&out);
    if exit_code != 0 || body.contains("713") || body.contains("501") {
        log(app, "warn", format!("SOAP {action}: code={exit_code}"));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_netsh_dns_es_y_en() {
        // Salida real localizada: el separador visual cambia, la IP no.
        let es = "\
\r
Configuraci\u{f3}n de IP para \"Wi-Fi\"\r
\r
    Servidores DNS . . . . . . : 94.140.14.14\r
                                              94.140.15.15\r
";
        let servers = parse_netsh_dns(es);
        assert_eq!(servers, vec!["94.140.14.14", "94.140.15.15"]);

        let en = "\
DNS Servers . . . . . . . . : 8.8.8.8
                               8.8.4.4
";
        assert_eq!(parse_netsh_dns(en), vec!["8.8.8.8", "8.8.4.4"]);

        // Sin DNS estatico (DHCP sin servers en la salida): vacio, no error.
        assert!(parse_netsh_dns("").is_empty());
    }

    #[test]
    fn parse_netsh_dns_dedup_y_rango() {
        assert_eq!(
            parse_netsh_dns("Servidores DNS : 1.1.1.1\n    : 1.1.1.1"),
            vec!["1.1.1.1"]
        );
        // 999.1.1.1 no tiene forma de IPv4 valida: no entra.
        assert!(parse_netsh_dns("DNS Servers : 999.1.1.1").is_empty());
    }

    #[test]
    fn parse_scutil_dns_v4_v6() {
        let out = "\
DNS configuration

resolver #1
  nameserver[0] : 8.8.8.8
  nameserver[1] : 2001:4860:4860::8888
  nameserver[2] : 1.1.1.1
";
        assert_eq!(
            parse_scutil_dns(out),
            vec!["8.8.8.8", "2001:4860:4860::8888", "1.1.1.1"]
        );
        // Lineas sin nameserver se ignoran (resolver domain, if_index...).
        assert!(parse_scutil_dns("resolver #1\n  domain: lan").is_empty());
    }

    #[test]
    fn parse_resolvectl_y_resolv_conf() {
        let out = "Global: 8.8.8.8 9.9.9.9\nenp3s0: 1.1.1.1 1.0.0.1";
        assert_eq!(
            parse_resolvectl_dns(out),
            vec!["8.8.8.8", "9.9.9.9", "1.1.1.1", "1.0.0.1"]
        );
        let conf = "\
# comment
nameserver 9.9.9.9
nameserver 149.112.112.112
";
        assert_eq!(
            parse_resolv_conf(conf),
            vec!["9.9.9.9", "149.112.112.112"]
        );
        assert!(parse_resolv_conf("# solo comentarios").is_empty());
    }

    #[test]
    fn parse_arp_windows_es_real() {
        // Salida real capturada en Windows en espanol (el caso reportado:
        // "Dispositivos encontrados: 0" con dispositivos en la tabla).
        let input = "\
Interfaz: 192.168.100.3 --- 0x3\r
  Direcci\u{f3}n de Internet          Direcci\u{f3}n f\u{ed}sica      Tipo\r
  192.168.100.1         f4-b0-ff-6f-83-c0     din\u{e1}mico\r
  192.168.100.8         cc-ba-bd-89-e2-d7     din\u{e1}mico\r
  192.168.100.255       ff-ff-ff-ff-ff-ff     est\u{e1}tico\r
  224.0.0.22            01-00-5e-00-00-16     est\u{e1}tico\r
";
        let devices = parse_arp(input).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].ip, "192.168.100.1");
        assert_eq!(devices[0].mac, "F4:B0:FF:6F:83:C0");
        assert_eq!(devices[1].ip, "192.168.100.8");
    }

    #[test]
    fn parse_arp_windows() {
        let input = "\
Interface: 192.168.1.100 --- 0x3
  Internet Address    Physical Address      Type
  192.168.1.1         00-50-56-dd-ee-ff     dynamic
  192.168.1.50        b8-27-eb-44-55-66     dynamic
  192.168.1.255       ff-ff-ff-ff-ff-ff     static";
        let devices = parse_arp(input).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].ip, "192.168.1.1");
        assert_eq!(devices[0].mac, "00:50:56:DD:EE:FF");
        assert_eq!(devices[0].vendor, "VMware");
        assert_eq!(devices[1].ip, "192.168.1.50");
        assert_eq!(devices[1].vendor, "Raspberry Pi");
    }

    #[test]
    fn parse_arp_linux() {
        let input = "\
? (192.168.1.1) at 00:50:56:dd:ee:ff [ether] on eth0
? (192.168.1.50) at b8:27:eb:44:55:66 [ether] on eth0";
        let devices = parse_arp(input).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].ip, "192.168.1.1");
        assert_eq!(devices[0].mac, "00:50:56:DD:EE:FF");
        assert_eq!(devices[0].vendor, "VMware");
    }

    #[test]
    fn parse_arp_empty() {
        let devices = parse_arp("").unwrap();
        assert!(devices.is_empty());
    }

    #[test]
    fn vendor_lookup_known() {
        assert_eq!(lookup_vendor("00:50:56:AA:BB:CC"), "VMware");
        assert_eq!(lookup_vendor("B8:27:EB:00:11:22"), "Raspberry Pi");
        assert_eq!(lookup_vendor("00:90:A9:01:02:03"), "Cisco");
    }

    #[test]
    fn vendor_lookup_unknown() {
        assert_eq!(lookup_vendor("FF:FF:FF:00:00:01"), "Desconocido");
    }

    #[test]
    fn dns_profiles_count() {
        // 2026: 5 clásicos + AdGuard + AdGuard Family + Mullvad + 3 DoH + restore.
        assert_eq!(dns_profiles().len(), 12);
        assert_eq!(dns_profiles()[0].id, "quad9");
        assert_eq!(dns_profiles()[11].id, "restore");
    }

    #[test]
    fn dns_profiles_2026_privacidad_antibloqueo() {
        let profiles = dns_profiles();
        let by_id = |id: &str| profiles.iter().find(|p| p.id == id).unwrap();
        let adguard = by_id("adguard");
        assert_eq!(adguard.servers, vec!["94.140.14.14", "94.140.15.15"]);
        let family = by_id("adguard_family");
        assert_eq!(family.servers, vec!["94.140.14.15", "94.140.15.16"]);
        let mullvad = by_id("mullvad");
        assert_eq!(mullvad.servers, vec!["194.242.2.2", "193.138.218.74"]);
        for p in [adguard, family, mullvad] {
            assert!(!p.label_es.is_empty() && !p.label_en.is_empty(), "{}", p.id);
        }
    }

    #[test]
    fn dns_profiles_sin_deriva() {
        // Blindaje anti-obsolescencia: ids únicos, IPs v4 válidas, etiquetas
        // ES/EN no vacías y `restore` último con lista vacía.
        let profiles = dns_profiles();
        let mut ids = std::collections::HashSet::new();
        for p in &profiles {
            assert!(ids.insert(p.id.clone()), "id duplicado: {}", p.id);
            assert!(!p.label_es.is_empty(), "label_es vacío: {}", p.id);
            assert!(!p.label_en.is_empty(), "label_en vacío: {}", p.id);
            for s in &p.servers {
                assert!(is_valid_ipv4_server(s), "IP inválida en {}: {s}", p.id);
            }
        }
        let last = profiles.last().unwrap();
        assert_eq!(last.id, "restore");
        assert!(last.servers.is_empty());
    }

    #[test]
    fn dns_profiles_doh_validos() {
        // Tendencia 2025-2026: los perfiles cifrados traen la plantilla
        // HTTPS del proveedor (DoH en Windows, DoT en Linux). Sin plantilla
        // no hay cifrado que fingir; restore jamás la lleva.
        let profiles = dns_profiles();
        let doh: Vec<_> = profiles.iter().filter(|p| p.doh.is_some()).collect();
        assert_eq!(doh.len(), 3, "perfiles DoH esperados: 3");
        for p in doh {
            let template = p.doh.as_deref().unwrap();
            assert!(template.starts_with("https://"), "plantilla sin https en {}: {template}", p.id);
            assert!(!template.ends_with('/'), "plantilla con slash final en {}: {template}", p.id);
            assert!(!p.servers.is_empty(), "perfil DoH sin servidores: {}", p.id);
            for s in &p.servers {
                assert!(is_valid_ipv4_server(s), "IP inválida en {}: {s}", p.id);
            }
        }
        let restore = profiles.last().unwrap();
        assert!(restore.doh.is_none(), "restore no debe llevar plantilla DoH");
    }

    #[test]
    fn ipv4_validator_rechaza_basura() {
        for good in ["9.9.9.9", "1.1.1.1", "94.140.14.14", "193.138.218.74", "0.0.0.0", "255.255.255.255"] {
            assert!(is_valid_ipv4_server(good), "{good}");
        }
        for bad in ["", "abc", "1.1.1", "1.1.1.1.1", "999.1.1.1", "1.1.1.256", "01.1.1.1", "1.1.1.-1", "1,1,1,1", " 1.1.1.1"] {
            assert!(!is_valid_ipv4_server(bad), "{bad}");
        }
    }

    #[test]
    fn gateway_english_ipconfig() {
        let out = "Windows IP Configuration\r\n\r\nWireless LAN adapter Wi-Fi:\r\n   IPv4 Address. . . . . . . . . . . : 192.168.1.50\r\n   Subnet Mask . . . . . . . . . . . : 255.255.255.0\r\n   Default Gateway . . . . . . . . . : 192.168.1.1\r\n";
        assert_eq!(
            windows_gateway_from_ipconfig(out).as_deref(),
            Some("192.168.1.1")
        );
    }

    #[test]
    fn gateway_spanish_ipconfig() {
        let out = "Configuraci\u{f3}n IP de Windows\r\n\r\nAdaptador de LAN inal\u{e1}mbrica Wi-Fi:\r\n   Direcci\u{f3}n IPv4 . . . . . . . . . . . . . : 192.168.1.50\r\n   M\u{e1}scara de subred . . . . . . . . . . . . : 255.255.255.0\r\n   Puerta de enlace predeterminada . . . . . : 192.168.1.1\r\n";
        assert_eq!(
            windows_gateway_from_ipconfig(out).as_deref(),
            Some("192.168.1.1")
        );
    }

    #[test]
    fn gateway_missing_returns_none() {
        assert_eq!(windows_gateway_from_ipconfig(""), None);
        let out = "Wireless LAN adapter Wi-Fi:\r\n   Media State . . . . . . . . . . . : Media disconnected\r\n";
        assert_eq!(windows_gateway_from_ipconfig(out), None);
    }

    #[test]
    fn iface_english_ipconfig() {
        let out = "Windows IP Configuration\r\n\r\nWireless LAN adapter Wi-Fi:\r\n   IPv4 Address. . . . . . . . . . . : 192.168.1.50\r\n";
        assert_eq!(
            windows_iface_from_ipconfig(out).as_deref(),
            Some("Wireless LAN adapter Wi-Fi")
        );
    }

    #[test]
    fn iface_spanish_ipconfig() {
        let out = "Configuraci\u{f3}n IP de Windows\r\n\r\nAdaptador de LAN inal\u{e1}mbrica Wi-Fi:\r\n   Direcci\u{f3}n IPv4 . . . . . . . . . . . . . : 192.168.1.50\r\n";
        assert_eq!(
            windows_iface_from_ipconfig(out).as_deref(),
            Some("Adaptador de LAN inal\u{e1}mbrica Wi-Fi")
        );
    }

    #[test]
    fn avg_ping_spanish_windows() {
        let out = "Estad\u{ed}sticas de ping para 8.8.8.8:\r\n    Paquetes: enviados = 4, recibidos = 4, perdidos = 0\r\nTiempos aproximados de ida y vuelta en milisegundos:\r\n    M\u{ed}nimo = 8ms, M\u{e1}ximo = 12ms, Media = 10ms";
        assert_eq!(parse_avg_ping(out, true), Some(10.0));
    }

    #[test]
    fn avg_ping_english_windows() {
        let out = "Ping statistics for 8.8.8.8:\r\n    Packets: Sent = 4, Received = 4, Lost = 0 (0% loss),\r\nApproximate round trip times in milli-seconds:\r\n    Minimum = 9ms, Maximum = 13ms, Average = 11ms";
        assert_eq!(parse_avg_ping(out, true), Some(11.0));
    }

    #[test]
    fn validate_protocol_acepta_solo_tcp_udp() {
        assert_eq!(validate_protocol("TCP").unwrap(), "TCP");
        assert_eq!(validate_protocol("UDP").unwrap(), "UDP");
        // Case-insensitive + trim: el IGD reporta mayusculas, pero el
        // valor llega del frontend y no debe fallar por formato.
        assert_eq!(validate_protocol("tcp").unwrap(), "TCP");
        assert_eq!(validate_protocol(" udp ").unwrap(), "UDP");
    }

    #[test]
    fn validate_protocol_rechaza_inyeccion_xml() {
        // Familia #11: cerrar el tag y meter elementos extra al body
        // SOAP hacia el router. Ninguno pasa la whitelist.
        assert!(validate_protocol(
            "TCP</NewProtocol><NewInternalClient>1.2.3.4</NewInternalClient><NewProtocol>UDP"
        )
        .is_err());
        assert!(validate_protocol("").is_err());
        assert!(validate_protocol("SCTP").is_err());
        assert!(validate_protocol("TCP UDP").is_err());
        assert!(validate_protocol("TCP>").is_err());
    }
}
