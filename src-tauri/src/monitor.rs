//! Monitor de tráfico de red en vivo: qué aplicaciones consumen la red,
//! hacia dónde van sus conexiones y totales de interfaz.

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, spawn_capture, temp_path, RunningOs};

// ────────────────────────────── Kill seguro ────

/// Procesos que NUNCA se terminan: matarlos con admin deja el sistema
/// inestable o tumba el propio NetFix. Windows los protege con PPL en las
/// builds recientes, pero la proteccion no es garantia en todas las
/// configuraciones: la lista es cinturon y tirantes. En minusculas.
const PROTECTED_PROCESSES: &[&str] = &[
    "csrss.exe",
    "smss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsm.exe",
    "dwm.exe",
    "system",
    "registry",
    "memcompression",
];

fn is_protected_process_name(name: &str) -> bool {
    let lower = name.trim().trim_matches('"').to_lowercase();
    PROTECTED_PROCESSES.iter().any(|p| lower == *p)
}

/// Primera columna CSV del `tasklist /FO CSV /NH` = nombre de imagen.
/// Linea INFO (sin resultados) o vacia -> None.
fn tasklist_image_name(content: &str) -> Option<String> {
    let line = content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("INFO:"))?;
    let first = line.split(',').next()?.trim().trim_matches('"').to_string();
    if first.is_empty() {
        None
    } else {
        Some(first)
    }
}

/// Pre-check del kill: resuelve el nombre del proceso por PID y rechaza
/// los criticos del sistema ANTES de ejecutar taskkill /F /T (con admin
/// tumba procesos que dejan el sistema inestable o el propio NetFix).
/// Fail-closed: si el nombre no se puede resolver, no se mata (la accion
/// es destructiva y el PID existe en la lista del monitor).
fn ensure_killable(app: &AppHandle, pid: u32) -> Result<(), String> {
    if pid <= 4 {
        // PID 0 = System Idle, 4 = System (Windows), 1 = init/launchd (unix).
        return Err(tr(
            "Ese PID es un proceso del sistema y no se puede terminar.",
            "That PID is a system process and cannot be terminated.",
        )
        .into());
    }
    let os = RunningOs::detect();
    if os != RunningOs::Windows {
        // macOS/Linux: launchd/init/systemd cubiertos por el techo de PID.
        return Ok(());
    }
    let out = temp_path("netfix_kill_name", "log");
    let code = run_capture_silent(
        &[
            "tasklist",
            "/FI",
            &format!("PID eq {pid}"),
            "/FO",
            "CSV",
            "/NH",
        ]
        .as_slice(),
        &out,
    );
    let content = read_output_file(&out);
    let Some(name) = tasklist_image_name(&content) else {
        return Err(tr(
            &format!("No se pudo identificar el proceso {pid}; no se termina."),
            &format!("Could not identify process {pid}; not terminating it."),
        )
        .into());
    };
    if is_protected_process_name(&name) {
        log(
            app,
            "warn",
            format!(
                "{}: {name} ({pid})",
                tr("Proceso critico del sistema bloqueado", "Critical system process blocked")
            ),
        );
        return Err(tr(
            &format!("{name} es un proceso critico del sistema y no se puede terminar."),
            &format!("{name} is a critical system process and cannot be terminated."),
        )
        .into());
    }
    Ok(())
}

// ────────────────────────────── ETW (Windows) ────
// Bytes de red por PID vía Microsoft-Windows-Kernel-Network.
// Requiere ejecutar como administrador; sin admin el monitor funciona igual
// pero sin columnas Rx/Tx por aplicación.

#[cfg(windows)]
mod etw {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    use ferrisetw::parser::Parser;
    use ferrisetw::provider::{kernel_providers, Provider};
    use ferrisetw::schema_locator::SchemaLocator;
    use ferrisetw::trace::KernelTrace;
    use ferrisetw::EventRecord;

    static ACC: OnceLock<Mutex<HashMap<u32, (u64, u64)>>> = OnceLock::new();
    static PREV: OnceLock<Mutex<HashMap<u32, (u64, u64)>>> = OnceLock::new();
    static HANDLE: OnceLock<Mutex<Option<KernelTrace>>> = OnceLock::new();

    fn map(
        lock: &'static OnceLock<Mutex<HashMap<u32, (u64, u64)>>>,
    ) -> &'static Mutex<HashMap<u32, (u64, u64)>> {
        lock.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn handle_lock() -> &'static Mutex<Option<KernelTrace>> {
        HANDLE.get_or_init(|| Mutex::new(None))
    }

    fn network_callback(record: &EventRecord, locator: &SchemaLocator) {
        if let Ok(schema) = locator.event_schema(record) {
            let pid = record.process_id();
            let parser = Parser::create(record, &schema);
            let rx: Option<u32> = parser.try_parse("bytes_received").ok();
            let tx: Option<u32> = parser.try_parse("bytes_sent").ok();
            if rx.is_some() || tx.is_some() {
                if let Ok(mut m) = map(&ACC).lock() {
                    let e = m.entry(pid).or_insert((0, 0));
                    e.0 += rx.unwrap_or(0) as u64;
                    e.1 += tx.unwrap_or(0) as u64;
                }
            }
        }
    }

    /// Inicia la sesión ETW del kernel (TCP/IP). Falla sin privilegios de admin.
    pub fn start() -> Result<(), String> {
        if handle_lock().lock().map(|g| g.is_some()).unwrap_or(false) {
            return Ok(());
        }
        let provider = Provider::kernel(&kernel_providers::TCP_IP_PROVIDER)
            .add_callback(network_callback)
            .build();
        let trace = KernelTrace::new()
            .named(String::from("NetFixMonitor"))
            .enable(provider)
            .start_and_process()
            .map_err(|e| format!("ETW: {e:?}"))?;
        *handle_lock().lock().map_err(|_| "Lock ETW")? = Some(trace);
        Ok(())
    }

    pub fn stop() {
        if let Ok(mut guard) = handle_lock().lock() {
            if let Some(trace) = guard.take() {
                let _ = trace.stop();
            }
        }
        if let Ok(mut a) = map(&ACC).lock() {
            a.clear();
        }
        if let Ok(mut p) = map(&PREV).lock() {
            p.clear();
        }
    }

    pub fn active() -> bool {
        handle_lock().lock().map(|g| g.is_some()).unwrap_or(false)
    }

    /// Delta de (rx, tx) del PID desde el último tick.
    pub fn delta_for(pid: u32) -> (u64, u64) {
        let cur = map(&ACC)
            .lock()
            .ok()
            .and_then(|m| m.get(&pid).copied())
            .unwrap_or((0, 0));
        let prev = map(&PREV)
            .lock()
            .ok()
            .and_then(|mut m| m.insert(pid, cur))
            .unwrap_or((0, 0));
        (
            cur.0.saturating_sub(prev.0),
            cur.1.saturating_sub(prev.1),
        )
    }
}

#[cfg(not(windows))]
mod etw {
    pub fn start() -> Result<(), String> {
        Err("ETW solo está disponible en Windows".into())
    }
    pub fn stop() {}
    pub fn active() -> bool {
        false
    }
    pub fn delta_for(_pid: u32) -> (u64, u64) {
        (0, 0)
    }
    pub fn has_data() -> bool {
        false
    }
}

pub struct MonitorState {
    pub running: Arc<AtomicBool>,
    pub child: Mutex<Option<Child>>,
}

impl Default for MonitorState {
    fn default() -> Self {
        MonitorState {
            running: Arc::new(AtomicBool::new(false)),
            child: Mutex::new(None),
        }
    }
}

const POLL_INTERVAL_MS: u64 = 1600;

#[derive(Clone, Serialize)]
pub struct AppTraffic {
    pub pid: u32,
    pub name: String,
    pub connections: u32,
    pub remote: String,
    pub rx: u64,
    pub tx: u64,
}

#[derive(Clone, Serialize)]
pub struct TrafficSnapshot {
    pub apps: Vec<AppTraffic>,
    pub total_rx: u64,
    pub total_tx: u64,
    pub timestamp_ms: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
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

// ────────────────────────────── Windows ────

fn windows_snapshot_body() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$conns = Get-NetTCPConnection | Where-Object { $_.State -eq 'Established' -and $_.RemoteAddress -notmatch '^(127\.|::1|0\.0\.0\.0|\[::)' }
$apps = @()
$conns | Group-Object OwningProcess | ForEach-Object {
    $g = $_
    $proc = Get-Process -Id $g.Name -ErrorAction SilentlyContinue
    $name = if ($proc) { $proc.ProcessName } else { 'desconocido' }
    $rem = @()
    $g.Group | Select-Object -First 6 | ForEach-Object { $rem += ($_.RemoteAddress + ':' + $_.RemotePort) }
    $apps += [pscustomobject]@{
        pid         = [int]$g.Name
        name        = $name
        connections = $g.Count
        remote      = ($rem -join ', ')
    }
}
$apps = $apps | Sort-Object connections -Descending | Select-Object -First 20
$rx = (Get-NetAdapterStatistics -ErrorAction SilentlyContinue | Measure-Object ReceivedBytes -Sum).Sum
$tx = (Get-NetAdapterStatistics -ErrorAction SilentlyContinue | Measure-Object SentBytes -Sum).Sum
[pscustomobject]@{
    apps    = @($apps)
    total_rx = if ($null -eq $rx) { 0 } else { [long]$rx }
    total_tx = if ($null -eq $tx) { 0 } else { [long]$tx }
} | ConvertTo-Json -Compress -Depth 5
"#
    .to_string()
}

/// Script persistente: un JSON por línea, para siempre (se mata desde Rust).
fn windows_persistent_script(interval_ms: u64) -> String {
    format!(
        "{{\n{}\n}}\nwhile ($true) {{\n  [Console]::Out.Flush()\n  Start-Sleep -Milliseconds {interval_ms}\n  {}\n  [Console]::Out.Flush()\n}}",
        windows_snapshot_body(),
        windows_snapshot_body()
    )
}

/// Parsea una línea JSON de PowerShell a TrafficSnapshot.
/// Si ETW está activo, añade los deltas de bytes por PID a cada app.
fn parse_snapshot_json(line: &str) -> Result<TrafficSnapshot, String> {
    let value: serde_json::Value =
        serde_json::from_str(line).map_err(|e| format!("JSON inválido: {e}"))?;
    let mut apps = Vec::new();
    let etw_on = etw::active();
    if let Some(arr) = value.get("apps").and_then(|v| v.as_array()) {
        for item in arr {
            let num = |k: &str| -> u64 { item.get(k).and_then(|v| v.as_u64()).unwrap_or(0) };
            let pid = num("pid") as u32;
            let (rx, tx) = if etw_on { etw::delta_for(pid) } else { (0, 0) };
            apps.push(AppTraffic {
                pid,
                name: item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                connections: num("connections") as u32,
                remote: item
                    .get("remote")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                rx,
                tx,
            });
        }
    }
    Ok(TrafficSnapshot {
        apps,
        total_rx: value.get("total_rx").and_then(|v| v.as_u64()).unwrap_or(0),
        total_tx: value.get("total_tx").and_then(|v| v.as_u64()).unwrap_or(0),
        timestamp_ms: now_ms(),
    })
}

fn snapshot_windows() -> Result<TrafficSnapshot, String> {
    let script = windows_snapshot_body();
    let ps = temp_path("netfix_mon", "ps1");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&ps, bytes).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_mon_out", "log");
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

    if code.is_err() || content.trim().is_empty() {
        return Ok(TrafficSnapshot {
            apps: Vec::new(),
            total_rx: 0,
            total_tx: 0,
            timestamp_ms: now_ms(),
        });
    }

    parse_snapshot_json(content.trim())
}

// ────────────────────────────── macOS ────

fn snapshot_macos() -> Result<TrafficSnapshot, String> {
    let out = temp_path("netfix_nettop", "log");
    let code = run_capture_silent(
        &["nettop", "-P", "-l", "1", "-n", "20", "-J", "bytes_in,bytes_out", "-d", "-x"],
        &out,
    );
    let content = read_output_file(&out);
    if code.is_err() {
        return Err("nettop no está disponible en este macOS.".into());
    }

    let mut apps = Vec::new();
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;

    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() || t.contains("bytes_in") || t.contains("process") {
            continue;
        }
        // Formato CSV: <pid> <nombre>,<bytes_in>,<bytes_out>
        let mut parts = t.split(',');
        let first = parts.next().unwrap_or("").trim();
        let rx: u64 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0);
        let tx: u64 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0);

        let (pid_str, name) = match first.find(char::is_whitespace) {
            Some(idx) => (&first[..idx], first[idx..].trim().to_string()),
            None => ("0", first.to_string()),
        };
        let pid = pid_str.parse().unwrap_or(0);
        total_rx += rx;
        total_tx += tx;
        apps.push(AppTraffic {
            pid,
            name: if name.is_empty() {
                format!("pid {pid}")
            } else {
                name
            },
            connections: 0,
            remote: String::new(),
            rx,
            tx,
        });
    }

    Ok(TrafficSnapshot {
        apps,
        total_rx,
        total_tx,
        timestamp_ms: now_ms(),
    })
}

// ────────────────────────────── Linux ────

fn linux_iface_totals() -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    if let Ok(content) = fs::read_to_string("/proc/net/dev") {
        for line in content.lines().skip(2) {
            if let Some(pos) = line.find(':') {
                let ifname = line[..pos].trim();
                if ifname == "lo" {
                    continue;
                }
                let rest: Vec<&str> = line[pos + 1..].split_whitespace().collect();
                if rest.len() >= 9 {
                    rx += rest[0].parse::<u64>().unwrap_or(0);
                    tx += rest[8].parse::<u64>().unwrap_or(0);
                }
            }
        }
    }
    (rx, tx)
}

fn linux_proc_name(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| format!("pid {pid}"))
}

fn snapshot_linux() -> Result<TrafficSnapshot, String> {
    let out = temp_path("netfix_ss", "log");
    let code = run_capture_silent(&["ss", "-tunap"], &out);
    let content = read_output_file(&out);
    if code.is_err() {
        return Err("ss no está disponible en este sistema.".into());
    }

    let mut by_pid: Vec<(u32, u32, Vec<String>)> = Vec::new();

    for line in content.lines() {
        if !line.starts_with("tcp") && !line.starts_with("udp") {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        let peer = cols[5].to_string();
        let remote_ok = !peer.starts_with("127.")
            && !peer.starts_with("::1")
            && !peer.starts_with("[::1]")
            && !peer.starts_with("0.0.0.0")
            && !peer.starts_with("[::]");
        let mut pid: Option<u32> = None;
        if let Some(idx) = line.find("pid=") {
            let digits: String = line[idx + 4..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            pid = digits.parse().ok();
        }
        let pid = match pid {
            Some(p) => p,
            None => continue,
        };
        if let Some(entry) = by_pid.iter_mut().find(|e| e.0 == pid) {
            entry.1 += 1;
            if remote_ok && !entry.2.contains(&peer) && entry.2.len() < 6 {
                entry.2.push(peer);
            }
        } else {
            by_pid.push((
                pid,
                1,
                if remote_ok {
                    vec![peer]
                } else {
                    Vec::new()
                },
            ));
        }
    }

    by_pid.sort_by(|a, b| b.1.cmp(&a.1));
    let apps: Vec<AppTraffic> = by_pid
        .into_iter()
        .take(20)
        .map(|(pid, connections, remote)| AppTraffic {
            pid,
            name: linux_proc_name(pid),
            connections,
            remote: remote.join(", "),
            rx: 0,
            tx: 0,
        })
        .collect();

    let (total_rx, total_tx) = linux_iface_totals();

    Ok(TrafficSnapshot {
        apps,
        total_rx,
        total_tx,
        timestamp_ms: now_ms(),
    })
}

// ────────────────────────────── Público ────

pub fn snapshot() -> Result<TrafficSnapshot, String> {
    match RunningOs::detect() {
        RunningOs::Windows => snapshot_windows(),
        RunningOs::Macos => snapshot_macos(),
        RunningOs::Linux => snapshot_linux(),
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

#[tauri::command]
pub fn start_monitor(
    app: AppHandle,
    state: State<'_, MonitorState>,
) -> Result<(), String> {
    if state.running.load(Ordering::SeqCst) {
        return Err("El monitor ya está en ejecución.".into());
    }
    state.running.store(true, Ordering::SeqCst);
    let flag = state.running.clone();
    let handle = app.clone();
    let os = RunningOs::detect();

    if os == RunningOs::Windows {
        // Bytes por aplicación vía ETW (solo con privilegios de administrador)
        match etw::start() {
            Ok(()) => log(&app, "info", tr("ETW activo: se mostrarán bytes ↓/↑ por aplicación.", "ETW active: per-app ↓/↑ bytes will be shown.")),
            Err(e) => log(
                &app,
                "warn",
                format!("{}: {e}", tr("ETW no disponible (sin permisos de administrador) — el monitor funcionará sin Rx/Tx por app",
                    "ETW unavailable (no admin) — monitor will run without per-app Rx/Tx")),
            ),
        }

        // Windows: un único proceso PowerShell persistente emite un JSON por
        // línea cada 1.6 s (mucho más ligero que lanzar PS en cada tick).
        let script = windows_persistent_script(POLL_INTERVAL_MS);
        let ps = temp_path("netfix_mon", "ps1");
        let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
        for unit in script.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&ps, bytes).map_err(|e| e.to_string())?;

        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&ps)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("{}: {e}", tr("No se pudo iniciar PowerShell", "Could not start PowerShell")))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| tr("No se pudo capturar la salida del monitor", "Could not capture monitor output").to_string())?;
        *state.child.lock().map_err(|_| tr("Lock del monitor", "Monitor lock").to_string())? = Some(child);

        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if !flag.load(Ordering::SeqCst) {
                    break;
                }
                if line.trim().is_empty() {
                    continue;
                }
                match parse_snapshot_json(&line) {
                    Ok(snap) => {
                        let _ = handle.emit("traffic", snap);
                    }
                    Err(_) => continue,
                }
            }
            // Al morir el proceso o detenerse el monitor, marca inactivo
            flag.store(false, Ordering::SeqCst);
            log(&handle, "info", tr("Monitor de tráfico detenido.", "Traffic monitor stopped."));
        });

        log(&app, "info", tr("Monitor de tráfico iniciado (muestreo cada 1.6 s).", "Traffic monitor started (sampling every 1.6 s)."));
        return Ok(());
    }

    // macOS / Linux: polling directo
    thread::spawn(move || {
        while flag.load(Ordering::SeqCst) {
            match snapshot() {
                Ok(snap) => {
                    let _ = handle.emit("traffic", snap);
                }
                Err(e) => log(&handle, "error", e),
            }
            thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }
    });

    log(&app, "info", tr("Monitor de tráfico iniciado (muestreo cada 1.6 s).", "Traffic monitor started (sampling every 1.6 s)."));
    Ok(())
}

#[tauri::command]
pub fn stop_monitor(app: AppHandle, state: State<'_, MonitorState>) -> Result<(), String> {
    if state.running.load(Ordering::SeqCst) {
        state.running.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = state.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            *guard = None;
        }
        etw::stop();
        log(&app, "info", tr("Monitor de tráfico detenido.", "Traffic monitor stopped."));
    }
    Ok(())
}

#[tauri::command]
pub fn kill_app(app: AppHandle, pid: u32) -> Result<(), String> {
    ensure_killable(&app, pid)?;
    let parts: Vec<String> = match RunningOs::detect() {
        RunningOs::Windows => vec![
            String::from("taskkill"),
            String::from("/PID"),
            pid.to_string(),
            String::from("/F"),
            String::from("/T"),
        ],
        RunningOs::Macos | RunningOs::Linux => vec![String::from("kill"), String::from("-9"), pid.to_string()],
        RunningOs::Other => return Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    };

    log(&app, "cmd", format!("> {} ({})", parts.join(" "), tr("matar", "kill")));
    let out = temp_path("netfix_kill_out", "log");
    let child = spawn_capture(&parts, &out)?;
    let code = crate::net_ops::finish_capture(child)?;
    let output = read_output_file(&out);
    if !output.trim().is_empty() {
        log(&app, "out", output.trim().to_string());
    }
    if code == 0 {
        log(&app, "success", format!("{} {pid}.", tr("Proceso", "Process")));
        Ok(())
    } else {
        Err(format!(
            "{}",
            tr(&format!("No se pudo terminar el proceso {pid} (código {code}). Puede requerir permisos de administrador."),
               &format!("Could not kill process {pid} (code {code}). May require admin privileges."))
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protege_los_criticos_del_sistema() {
        for name in [
            "csrss.exe",
            "CSRSS.EXE",
            "winlogon.exe",
            "services.exe",
            "lsass.exe",
            "dwm.exe",
        ] {
            assert!(is_protected_process_name(name), "{name} no protegido");
        }
    }

    #[test]
    fn protege_sin_extension_y_nucleo() {
        // System (PID 4), Registry y MemCompression no llevan .exe y el
        // tasklist los reporta sin comillas en algunas builds.
        for name in ["System", "Registry", "MemCompression", " system "] {
            assert!(is_protected_process_name(name), "{name} no protegido");
        }
    }

    #[test]
    fn no_protege_aplicaciones_normales() {
        for name in ["chrome.exe", "netfix.exe", "explorer.exe", "svchost.exe", "curl.exe"] {
            assert!(!is_protected_process_name(name), "{name} protegido de mas");
        }
    }

    #[test]
    fn tasklist_csv_extrae_el_nombre_de_imagen() {
        // Windows ES: primera columna localizada pero la estructura CSV es fija.
        let es = r#""csrss.exe","776","Services","0","1.234 K"
"#;
        assert_eq!(tasklist_image_name(es).as_deref(), Some("csrss.exe"));
        let en = r#""chrome.exe","4242","Console","1","120.000 K"
"#;
        assert_eq!(tasklist_image_name(en).as_deref(), Some("chrome.exe"));
    }

    #[test]
    fn tasklist_sin_resultados_o_vacio_da_none() {
        assert_eq!(tasklist_image_name("INFO: No se estan ejecutando tareas que coincidan con los criterios especificados.\r\n"), None);
        assert_eq!(tasklist_image_name(""), None);
        assert_eq!(tasklist_image_name("\r\n\r\n"), None);
    }
}
