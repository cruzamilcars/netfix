//! Diagnóstico de red: estado de interfaces, ping, traceroute y consultas DNS.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::i18n::tr;
use crate::net_ops::{RunningOs, temp_path, read_output_file, run_capture_silent};

const TRACE_TIMEOUT_SECS: u64 = 180;

#[derive(Serialize)]
pub struct NetInterface {
    pub name: String,
    pub mac: Option<String>,
    pub ipv4: Vec<String>,
    pub gateway: Vec<String>,
    pub dns: Vec<String>,
}

#[derive(Serialize)]
pub struct NetworkInfo {
    pub os: String,
    pub interfaces: Vec<NetInterface>,
}

#[derive(Serialize)]
pub struct PingResult {
    pub output: String,
    pub packets_received: Option<u32>,
    pub avg_ms: Option<f64>,
}

#[derive(Serialize)]
pub struct PingMonitorResult {
    pub host: String,
    /// Muestras intentadas (3-10).
    pub samples: u32,
    /// Muestras con respuesta.
    pub ok_samples: u32,
    /// % de muestras sin respuesta (0-100, 1 decimal).
    pub loss_pct: f64,
    pub avg_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// "ok" | "degraded" | "risk" | "unknown" (todas fallaron).
    pub status: String,
}

/// Estadisticas puras de un monitor: entrada = avg_ms por muestra
/// (None = la muestra fallo). Umbrales: perdida >=20% o latencia media
/// >=150 ms -> risk; cualquier perdida o >=80 ms -> degraded.
pub fn ping_stats(samples: &[Option<f64>]) -> (u32, f64, Option<f64>, Option<f64>, Option<f64>, &'static str) {
    let total = samples.len() as u32;
    let ok: Vec<f64> = samples.iter().filter_map(|s| *s).collect();
    let ok_count = ok.len() as u32;
    let loss_pct = if total == 0 {
        100.0
    } else {
        ((total - ok_count) as f64 * 1000.0 / total as f64).round() / 10.0
    };
    if ok.is_empty() {
        return (0, loss_pct, None, None, None, "unknown");
    }
    let avg = (ok.iter().sum::<f64>() / ok.len() as f64 * 10.0).round() / 10.0;
    let min = ok.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = ok.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let status = if loss_pct >= 20.0 || avg >= 150.0 {
        "risk"
    } else if loss_pct > 0.0 || avg >= 80.0 {
        "degraded"
    } else {
        "ok"
    };
    (ok_count, loss_pct, Some(avg), Some(min), Some(max), status)
}

#[derive(Clone, Serialize)]
struct LogEvent {
    level: String,
    message: String,
}

fn log(app: &AppHandle, level: &str, message: impl Into<String>) {
    let _ = app.emit(
        "log",
        LogEvent {
            level: level.to_string(),
            message: message.into(),
        },
    );
}

fn write_temp_file(content: &str, ext: &str) -> Result<std::path::PathBuf, String> {
    let path = temp_path("netfix_script", ext);
    fs::write(&path, content).map_err(|e| format!("No se pudo escribir script temporal: {e}"))?;
    Ok(path)
}

// ────────────────────────────── Estado de red ────

fn windows_network_script() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$out = @()
Get-NetAdapter | Where-Object { $_.Status -eq 'Up' } | ForEach-Object {
    $a = $_
    $conf = $a | Get-NetIPConfiguration
    $obj = [pscustomobject]@{
        name    = $a.Name
        mac     = $a.MacAddress
        ipv4    = @($conf.IPv4Address.IPAddress)
        gateway = @($conf.IPv4DefaultGateway.NextHop)
        dns     = @($conf.DNSServer.ServerAddresses)
    }
    $out += $obj
}
if ($out.Count -eq 0) {
    '[]' | Out-String
} else {
    $out | ConvertTo-Json -Compress -Depth 4
}
"#
    .to_string()
}

fn macos_network_script() -> String {
    r#"
echo "===IFCONFIG==="
ifconfig
echo "===ROUTE==="
route -n get default 2>/dev/null | grep -E 'gateway|interface'
echo "===DNS==="
scutil --dns 2>/dev/null | grep 'nameserver\[' | sort -u
"#
    .to_string()
}

fn parse_windows_network(output: &str) -> Vec<NetInterface> {
    let mut interfaces = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(output) {
        let arr = match value {
            serde_json::Value::Array(a) => a,
            _ => vec![value],
        };
        for item in arr {
            let g = |k: &str| -> Vec<String> {
                item.get(k)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let s = |k: &str| -> Option<String> {
                item.get(k).and_then(|v| v.as_str().map(|s| s.to_string()))
            };
            interfaces.push(NetInterface {
                name: s("name").unwrap_or_else(|| "?".into()),
                mac: s("mac"),
                ipv4: g("ipv4"),
                gateway: g("gateway"),
                dns: g("dns"),
            });
        }
    }
    interfaces
}

fn parse_macos_network(output: &str) -> Vec<NetInterface> {
    let mut interfaces = Vec::new();
    let mut current: Option<NetInterface> = None;
    let mut in_iface = false;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("===IFCONFIG===") {
            in_iface = true;
            continue;
        }
        if trimmed.starts_with("===") {
            in_iface = false;
            continue;
        }
        if !in_iface {
            continue;
        }
        if trimmed.is_empty() {
            if let Some(iface) = current.take() {
                if !iface.ipv4.is_empty() {
                    interfaces.push(iface);
                }
            }
            continue;
        }
        if trimmed.contains(": flags=") {
            if let Some(iface) = current.take() {
                if !iface.ipv4.is_empty() {
                    interfaces.push(iface);
                }
            }
            let name = trimmed.split(':').next().unwrap_or("?").to_string();
            current = Some(NetInterface {
                name,
                mac: None,
                ipv4: Vec::new(),
                gateway: Vec::new(),
                dns: Vec::new(),
            });
            continue;
        }
        if let Some(iface) = current.as_mut() {
            if let Some(rest) = trimmed.strip_prefix("inet ") {
                iface.ipv4.push(rest.split_whitespace().next().unwrap_or("").to_string());
            } else if let Some(rest) = trimmed.strip_prefix("ether ") {
                iface.mac = Some(rest.split_whitespace().next().unwrap_or("").to_string());
            } else if trimmed.starts_with("gateway:") {
                iface.gateway.push(
                    trimmed
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("")
                        .to_string(),
                );
            } else if trimmed.starts_with("interface:") {
                // la interfaz por defecto se refleja en el nombre
            }
        }
    }
    if let Some(iface) = current.take() {
        if !iface.ipv4.is_empty() {
            interfaces.push(iface);
        }
    }

    // DNS: líneas "nameserver[0] : 1.1.1.1"
    let mut dns: Vec<String> = Vec::new();
    for line in output.lines() {
        if let Some(pos) = line.find("nameserver[") {
            let rest = &line[pos..];
            if let Some(c) = rest.find(':') {
                let ip = rest[c + 1..].trim().to_string();
                if !ip.is_empty() && !dns.contains(&ip) {
                    dns.push(ip);
                }
            }
        }
    }
    for iface in interfaces.iter_mut() {
        iface.dns = dns.clone();
    }
    interfaces
}

fn parse_linux_network(output: &str) -> Vec<NetInterface> {
    let mut interfaces = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(output) {
        if let Some(arr) = value.as_array() {
            for item in arr {
                let name = item
                    .get("ifname")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string();
                let mac = item.get("address").and_then(|v| v.as_str()).map(|s| s.to_string());
                let mut ipv4 = Vec::new();
                if let Some(addrs) = item.get("addr_info").and_then(|v| v.as_array()) {
                    for a in addrs {
                        if a.get("family").and_then(|v| v.as_str()) == Some("inet") {
                            if let Some(ip) = a.get("local").and_then(|v| v.as_str()) {
                                ipv4.push(ip.to_string());
                            }
                        }
                    }
                }
                interfaces.push(NetInterface {
                    name,
                    mac,
                    ipv4,
                    gateway: Vec::new(),
                    dns: Vec::new(),
                });
            }
        }
    }
    interfaces
}

fn linux_default_gateway() -> Vec<String> {
    let mut out = Vec::new();
    let script = r#"ip -j route show default 2>/dev/null"#;
    let path = match write_temp_file(script, "sh") {
        Ok(p) => p,
        Err(_) => return out,
    };
    let out_file = temp_path("netfix_route", "log");
    if let Ok(0) = run_capture_silent(&["sh", path.to_str().unwrap()], &out_file) {
        let content = read_output_file(&out_file);
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&content) {
            if let Some(arr) = value.as_array() {
                for item in arr {
                    if let Some(gw) = item.get("gateway").and_then(|v| v.as_str()) {
                        out.push(gw.to_string());
                    }
                }
            }
        }
    }
    let _ = fs::remove_file(&path);
    out
}

#[tauri::command]
pub fn get_network_info() -> Result<NetworkInfo, String> {
    let os = RunningOs::detect();
    let (os_name, interfaces) = match os {
        RunningOs::Windows => {
            let script = windows_network_script();
            let ps = write_temp_file(&script, "ps1")?;
            let out = temp_path("netfix_netinfo", "log");
            let code = run_capture_silent(
                &[
                    "powershell",
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    ps.to_str().unwrap(),
                ],
                &out,
            );
            let _ = fs::remove_file(&ps);
            let content = read_output_file(&out);
            if code.is_ok() {
                (String::from("Windows"), parse_windows_network(&content))
            } else {
                (String::from("Windows"), Vec::new())
            }
        }
        RunningOs::Macos => {
            let script = macos_network_script();
            let sh = write_temp_file(&script, "sh")?;
            let out = temp_path("netfix_netinfo", "log");
            let code = run_capture_silent(&["sh", sh.to_str().unwrap()], &out);
            let _ = fs::remove_file(&sh);
            let content = read_output_file(&out);
            let mut ifaces = parse_macos_network(&content);
            // gateway de la interfaz por defecto
            if let Ok(0) = run_capture_silent(&["route", "-n", "get", "default"], &out) {
                let route_out = read_output_file(&out);
                for line in route_out.lines() {
                    let t = line.trim();
                    if let Some(rest) = t.strip_prefix("gateway:") {
                        let gw = rest.trim().to_string();
                        if !gw.is_empty() {
                            if let Some(iface) = ifaces.first_mut() {
                                iface.gateway.push(gw);
                            }
                        }
                    }
                }
            }
            if code.is_ok() {
                (String::from("macOS"), ifaces)
            } else {
                (String::from("macOS"), Vec::new())
            }
        }
        RunningOs::Linux => {
            let out = temp_path("netfix_netinfo", "log");
            let code = run_capture_silent(&["ip", "-j", "addr", "show"], &out);
            let content = read_output_file(&out);
            let mut ifaces = if code.is_ok() {
                parse_linux_network(&content)
            } else {
                Vec::new()
            };
            let gw = linux_default_gateway();
            if !gw.is_empty() {
                for iface in ifaces.iter_mut() {
                    iface.gateway = gw.clone();
                }
            }
            let resolv = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
            let mut dns = Vec::new();
            for line in resolv.lines() {
                if let Some(rest) = line.trim().strip_prefix("nameserver") {
                    let ip = rest.trim().to_string();
                    if !ip.is_empty() {
                        dns.push(ip);
                    }
                }
            }
            for iface in ifaces.iter_mut() {
                iface.dns = dns.clone();
            }
            (String::from("Linux"), ifaces)
        }
        RunningOs::Other => return Err("Sistema operativo no soportado".into()),
    };

    Ok(NetworkInfo {
        os: os_name,
        interfaces,
    })
}

// ────────────────────────────── Validación y utilidades ────

/// Valida un host (nombre, IPv4 o IPv6): evita inyección de flags
/// (p. ej. "-v") y caracteres peligrosos en los comandos.
pub(crate) fn validate_host(host: &str) -> Result<String, String> {
    let h = host.trim();
    if h.is_empty() {
        return Err("Indica un host válido (p. ej. google.com o 8.8.8.8).".into());
    }
    if h.len() > 253 || h.starts_with('-') || h.starts_with('.') {
        return Err(format!("Host inválido: «{h}»."));
    }
    let ok = h
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':');
    if !ok {
        return Err(format!(
            "Host inválido: «{h}». Usa letras, números, punto, guion o dos puntos (IPv6)."
        ));
    }
    Ok(h.to_string())
}

/// Comprueba si un ejecutable existe en el PATH o en rutas estándar de Unix.
fn bin_exists(name: &str) -> bool {
    #[cfg(windows)]
    {
        let path = std::env::var("PATH").unwrap_or_default();
        for dir in path.split(';') {
            let p = Path::new(dir).join(format!("{name}.exe"));
            if p.exists() {
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        for base in ["/usr/bin", "/bin", "/usr/sbin", "/sbin", "/usr/local/bin"] {
            if Path::new(base).join(name).exists() {
                return true;
            }
        }
        false
    }
}

// ────────────────────────────── Ping ────

/// Extrae un valor numérico en ms del texto que sigue a '=' o '<'.
/// Soporta "12ms", "12 ms", "12,5", "<1ms".
fn extract_ms(after_marker: &str) -> Option<f64> {
    let t = after_marker.trim();
    let t = t.strip_prefix('<').unwrap_or(t);
    let mut num = String::new();
    for c in t.chars() {
        if c.is_ascii_digit() || c == ',' || c == '.' {
            num.push(c);
        } else if !num.is_empty() {
            break;
        }
    }
    if num.is_empty() {
        None
    } else {
        num.replace(',', ".").parse::<f64>().ok()
    }
}

/// Parseo independiente del idioma: cuenta respuestas por "ttl=" y promedia
/// los tiempos individuales ("time=", "tiempo=", "<1ms").
pub(crate) fn parse_ping(output: &str) -> (Option<u32>, Option<f64>) {
    let mut received_count = 0u32;
    let mut total = 0f64;
    let mut times = 0u32;

    for raw in output.lines() {
        let lower = raw.to_lowercase();
        if lower.contains("ttl=") {
            received_count += 1;
        }
        // Windows: "Tiempo=12ms" / "Time=12ms"; Linux/macOS: "time=12.3 ms"
        let marker_pos = lower.find("time=").or_else(|| lower.find("tiempo="));
        if let Some(pos) = marker_pos {
            // Busca el '=' real en la línea original (mismo offset que lower)
            if let Some(v) = extract_ms(&raw[pos + 5..]) {
                total += v;
                times += 1;
            }
        } else if lower.contains("<1ms") || lower.contains("time<1ms") || lower.contains("tiempo<1ms") {
            total += 0.5;
            times += 1;
        }
    }

    (
        (received_count > 0).then_some(received_count),
        (times > 0).then_some(total / times as f64),
    )
}

/// Monitor continuo corto: N muestras de ping (3-10, default 5) con 1 s
/// entre ellas y veredicto por umbrales (perdida/latencia). Reusa
/// ping_host por muestra; cada muestra fallida cuenta como perdida.
#[tauri::command]
pub fn ping_monitor(app: AppHandle, host: String, samples: Option<u32>) -> Result<PingMonitorResult, String> {
    let host = validate_host(&host)?;
    let n = samples.unwrap_or(5).clamp(3, 10);
    let mut results: Vec<Option<f64>> = Vec::with_capacity(n as usize);
    for i in 0..n {
        if i > 0 {
            thread::sleep(std::time::Duration::from_secs(1));
        }
        let sample = ping_host(app.clone(), host.clone())
            .ok()
            .and_then(|r| r.avg_ms);
        results.push(sample);
    }
    let (ok_samples, loss_pct, avg_ms, min_ms, max_ms, status) = ping_stats(&results);
    Ok(PingMonitorResult {
        host,
        samples: n,
        ok_samples,
        loss_pct,
        avg_ms,
        min_ms,
        max_ms,
        status: status.to_string(),
    })
}

#[tauri::command]
pub fn ping_host(app: AppHandle, host: String) -> Result<PingResult, String> {
    let host = validate_host(&host)?;
    let os = RunningOs::detect();
    let out = temp_path("netfix_ping", "log");
    let code = match os {
        RunningOs::Windows => run_capture_silent(&["ping", "-n", "4", &host], &out),
        RunningOs::Macos | RunningOs::Linux => {
            run_capture_silent(&["ping", "-c", "4", &host], &out)
        }
        RunningOs::Other => return Err("Sistema operativo no soportado".into()),
    };
    let output = read_output_file(&out);
    log(&app, "cmd", format!("> ping {host}"));
    for line in output.lines() {
        let t = line.trim_end();
        if !t.is_empty() {
            log(&app, "out", t);
        }
    }
    match code {
        Ok(_) => {
            let (received, avg) = parse_ping(&output);
            Ok(PingResult {
                output,
                packets_received: received,
                avg_ms: avg,
            })
        }
        Err(e) => Err(e),
    }
}

// ────────────────────────────── Traceroute (streaming) ────

#[tauri::command]
pub fn trace_route(app: AppHandle, host: String) -> Result<String, String> {
    let host = validate_host(&host)?;
    let os = RunningOs::detect();
    let parts: Vec<String> = match os {
        RunningOs::Windows => vec![
            "tracert".into(),
            "-d".into(),
            "-h".into(),
            "20".into(),
            host.clone(),
        ],
        RunningOs::Macos => vec![
            "traceroute".into(),
            "-n".into(),
            "-m".into(),
            "20".into(),
            host.clone(),
        ],
        RunningOs::Linux => {
            // traceroute no viene de serie en muchas distros; tracepath sí (iputils)
            if bin_exists("traceroute") {
                vec![
                    "traceroute".into(),
                    "-n".into(),
                    "-m".into(),
                    "20".into(),
                    host.clone(),
                ]
            } else if bin_exists("tracepath") {
                log(&app, "warn", tr("traceroute no encontrado; usando tracepath.", "traceroute not found; using tracepath."));
                vec!["tracepath".into(), "-n".into(), host.clone()]
            } else {
                return Err(
                    tr("Ni traceroute ni tracepath están instalados. Instala iputils-tracepath o traceroute.",
                       "Neither traceroute nor tracepath is installed. Install iputils-tracepath or traceroute.").into(),
                );
            }
        }
        RunningOs::Other => return Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    };

    log(&app, "cmd", format!("> {}", parts.join(" ")));

    let mut cmd = Command::new(&parts[0]);
    cmd.args(&parts[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar '{}': {e}", parts[0]))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "No se pudo capturar la salida".to_string())?;

    let handle = app.clone();
    let reader = thread::spawn(move || {
        let mut buf = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match buf.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let t = line.trim_end();
                    if !t.is_empty() {
                        let _ = handle.emit(
                            "log",
                            LogEvent {
                                level: "out".into(),
                                message: t.to_string(),
                            },
                        );
                    }
                }
            }
        }
    });

    let status = crate::net_ops::wait_with_timeout(&mut child, TRACE_TIMEOUT_SECS);
    let _ = reader.join();

    match status {
        Some(code) => {
                log(
                    &app,
                    "info",
                    format!("{} (código {code})", tr("Traceroute finalizado", "Traceroute finished")),
                );
                Ok(format!("{} {code}", tr("Traceroute completado con código", "Traceroute completed with code")))
        }
        None => Err(format!(
            "{}", tr(&format!("Traceroute agotó el tiempo límite ({TRACE_TIMEOUT_SECS} s)."),
                      &format!("Traceroute timed out ({TRACE_TIMEOUT_SECS} s)."))
        )),
    }
}

// ────────────────────────────── Consulta DNS ────

#[tauri::command]
pub fn dns_lookup(app: AppHandle, host: String) -> Result<String, String> {
    let host = validate_host(&host)?;
    let os = RunningOs::detect();
    let parts: Vec<String> = match os {
        RunningOs::Windows | RunningOs::Macos => vec!["nslookup".into(), host.clone()],
        RunningOs::Linux => {
            // nslookup requiere dnsutils; "host" y getent son alternativas base
            if bin_exists("nslookup") {
                vec!["nslookup".into(), host.clone()]
            } else if bin_exists("host") {
                log(&app, "warn", tr("nslookup no encontrado; usando host.", "nslookup not found; using host."));
                vec!["host".into(), host.clone()]
            } else {
                log(&app, "warn", tr("nslookup/host no encontrados; usando getent.", "nslookup/host not found; using getent."));
                vec!["getent".into(), "hosts".into(), host.clone()]
            }
        }
        RunningOs::Other => return Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    };
    let refs: Vec<&str> = parts.iter().map(|s| s.as_str()).collect();
    let out = temp_path("netfix_nslookup", "log");
    let code = run_capture_silent(&refs, &out);
    let output = read_output_file(&out);
    log(&app, "cmd", format!("> {}", parts.join(" ")));
    for line in output.lines() {
        let t = line.trim_end();
        if !t.is_empty() {
            log(&app, "out", t);
        }
    }
    match code {
        Ok(_) => Ok(output),
        Err(e) => Err(e),
    }
}

// ────────────────────────────── Tests ────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_ms_formats() {
        assert_eq!(extract_ms("12ms"), Some(12.0));
        assert_eq!(extract_ms("12 ms "), Some(12.0));
        assert_eq!(extract_ms("12,5"), Some(12.5));
        assert_eq!(extract_ms("12.5 ms"), Some(12.5));
        assert_eq!(extract_ms("abc"), None);
        assert_eq!(extract_ms(""), None);
    }

    #[test]
    fn parse_ping_spanish_windows() {
        let out = "\
Haciendo ping a 142.250.78.14 con 32 bytes de datos:
Respuesta desde 142.250.78.14: bytes=32 tiempo=25ms TTL=118
Respuesta desde 142.250.78.14: bytes=32 tiempo=27ms TTL=118
Respuesta desde 142.250.78.14: bytes=32 tiempo=23ms TTL=118
Tiempo de espera agotado para esta solicitud.
Respuesta desde 142.250.78.14: bytes=32 tiempo<1ms TTL=118";
        let (received, avg) = parse_ping(out);
        assert_eq!(received, Some(4)); // 3 con tiempo + 1 <1ms (sin ttl en la última? sí tiene TTL)
        let a = avg.unwrap();
        assert!((a - 18.833).abs() < 0.1, "avg={a}");
    }

    #[test]
    fn parse_ping_english_windows() {
        let out = "\
Pinging google.com [142.250.78.14] with 32 bytes of data:
Reply from 142.250.78.14: bytes=32 time=19ms TTL=118
Reply from 142.250.78.14: bytes=32 time=21ms TTL=118
Reply from 142.250.78.14: bytes=32 time=20ms TTL=118
Reply from 142.250.78.14: bytes=32 time=20ms TTL=118";
        let (received, avg) = parse_ping(out);
        assert_eq!(received, Some(4));
        assert!((avg.unwrap() - 20.0).abs() < 0.01);
    }

    #[test]
    fn parse_ping_unix() {
        let out = "\
64 bytes from 142.250.78.14: icmp_seq=1 ttl=118 time=10.5 ms
64 bytes from 142.250.78.14: icmp_seq=2 ttl=118 time=12.5 ms";
        let (received, avg) = parse_ping(out);
        assert_eq!(received, Some(2));
        assert!((avg.unwrap() - 11.5).abs() < 0.01);
    }

    #[test]
    fn ping_stats_umbrales() {
        // Todo ok y rapido.
        let (ok, loss, avg, min, max, status) =
            ping_stats(&[Some(10.0), Some(20.0), Some(15.0)]);
        assert_eq!((ok, loss, status), (3, 0.0, "ok"));
        assert_eq!(avg, Some(15.0));
        assert_eq!(min, Some(10.0));
        assert_eq!(max, Some(20.0));

        // Perdida parcial -> degraded; perdida >=20% -> risk.
        let (_, loss2, _, _, _, status2) = ping_stats(&[Some(10.0), None, Some(10.0), Some(10.0), Some(10.0)]);
        assert_eq!(loss2, 20.0);
        assert_eq!(status2, "risk");
        let (_, _, _, _, _, status3) =
            ping_stats(&[Some(10.0), None, Some(10.0), Some(10.0), Some(10.0), Some(10.0)]);
        assert_eq!(status3, "degraded");

        // Latencia alta sin perdida -> degraded; muy alta -> risk.
        let (_, _, avg4, _, _, status4) = ping_stats(&[Some(200.0), Some(200.0)]);
        assert_eq!(avg4, Some(200.0));
        assert_eq!(status4, "risk");
        let (_, _, _, _, _, status5) = ping_stats(&[Some(90.0)]);
        assert_eq!(status5, "degraded");

        // Todo fallo -> unknown, sin medias inventadas.
        let (ok6, loss6, avg6, _, _, status6) = ping_stats(&[None, None]);
        assert_eq!((ok6, avg6, status6), (0, None, "unknown"));
        assert_eq!(loss6, 100.0);
    }

    #[test]
    fn validate_host_ok() {
        assert_eq!(validate_host("google.com").unwrap(), "google.com");
        assert_eq!(validate_host(" 8.8.8.8 ").unwrap(), "8.8.8.8");
        assert_eq!(validate_host("::1").unwrap(), "::1");
        assert_eq!(validate_host("mi-servidor.local").unwrap(), "mi-servidor.local");
    }

    #[test]
    fn validate_host_rejects_flags_and_garbage() {
        assert!(validate_host("-v").is_err());
        assert!(validate_host("").is_err());
        assert!(validate_host("a b").is_err());
        assert!(validate_host("hola;rm").is_err());
        assert!(validate_host(".com").is_err());
    }
}