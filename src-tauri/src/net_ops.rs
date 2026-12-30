//! Lógica de red multiplataforma de NetFix.
//!
//! Detecta el sistema operativo, construye el plan de comandos nativos
//! necesario para cada acción y los ejecuta de forma silenciosa,
//! elevando privilegios cuando es necesario:
//!   - Windows: UAC (Start-Process -Verb RunAs)
//!   - macOS:   "osascript ... with administrator privileges"
//!   - Linux:   pkexec (polkit)

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::i18n::tr;

/// Límite de espera para cada comando (segundos).
const CMD_TIMEOUT_SECS: u64 = 120;

/// En Windows: flag CREATE_NO_WINDOW (evita ventanas de consola fantasma).
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ────────────────────────────────────────────── Tipos públicos ────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunningOs {
    Windows,
    Macos,
    Linux,
    Other,
}

impl RunningOs {
    pub fn detect() -> Self {
        if cfg!(target_os = "windows") {
            RunningOs::Windows
        } else if cfg!(target_os = "macos") {
            RunningOs::Macos
        } else if cfg!(target_os = "linux") {
            RunningOs::Linux
        } else {
            RunningOs::Other
        }
    }

    pub fn display(&self) -> &'static str {
        match self {
            RunningOs::Windows => "Windows",
            RunningOs::Macos => "macOS",
            RunningOs::Linux => "Linux",
            RunningOs::Other => "Otro",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    RenewIp,
    FlushDns,
    DeepReset,
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::RenewIp => "Renovar IP",
            Action::FlushDns => "Limpiar DNS (Flush)",
            Action::DeepReset => "Reseteo Profundo de Red",
        }
    }
}

#[derive(Serialize)]
pub struct OsInfo {
    pub name: String,
    pub detail: String,
    /// Hostname de la maquina (COMPUTERNAME en Windows, HOSTNAME en unix;
    /// vacio si el entorno no lo trae — el informe lo omite).
    pub hostname: String,
}

#[derive(Serialize)]
pub struct Summary {
    pub action: String,
    pub ok: bool,
    pub steps_ok: usize,
    pub steps_failed: usize,
    pub elapsed_ms: u128,
}

#[derive(Clone, Serialize)]
struct LogEvent {
    level: String,
    message: String,
}

// ────────────────────────────────────────────── Plan de comandos ────

#[derive(Clone, Copy, PartialEq, Eq)]
enum Elevation {
    /// Sin privilegios.
    None,
    /// Intenta sin privilegios y, si falla, eleva automáticamente.
    Auto,
    /// Eleva siempre (UAC / diálogo de admin / polkit).
    Required,
}

struct Step {
    title: String,
    cmd: Vec<String>,
    elevation: Elevation,
    settle: Duration,
}

fn s(title: impl Into<String>, cmd: &[&str], elevation: Elevation, settle: u64) -> Step {
    Step {
        title: title.into(),
        cmd: cmd.iter().map(|c| c.to_string()).collect(),
        elevation,
        settle: Duration::from_secs(settle),
    }
}

fn plan(os: RunningOs, action: Action, iface: &str) -> Vec<Step> {
    match (os, action) {
        (RunningOs::Windows, Action::RenewIp) => vec![
            s(
                "Liberando la concesión IP actual (ipconfig /release)",
                &["ipconfig", "/release"],
                Elevation::Required,
                1,
            ),
            s(
                "Solicitando una nueva IP al DHCP (ipconfig /renew)",
                &["ipconfig", "/renew"],
                Elevation::Required,
                0,
            ),
        ],
        (RunningOs::Windows, Action::FlushDns) => vec![s(
            "Vaciando la caché DNS (ipconfig /flushdns)",
            &["ipconfig", "/flushdns"],
            Elevation::None,
            0,
        )],
        (RunningOs::Windows, Action::DeepReset) => vec![
            s(
                "Restableciendo el catálogo Winsock (netsh winsock reset)",
                &["netsh", "winsock", "reset"],
                Elevation::Required,
                0,
            ),
            s(
                "Restableciendo la pila TCP/IP (netsh int ip reset)",
                &["netsh", "int", "ip", "reset"],
                Elevation::Required,
                0,
            ),
        ],
        (RunningOs::Macos, Action::RenewIp) => vec![
            s(
                format!("Apagando la interfaz {iface} (ifconfig {iface} down)"),
                &["ifconfig", iface, "down"],
                Elevation::Required,
                3,
            ),
            s(
                format!("Encendiendo la interfaz {iface} (ifconfig {iface} up)"),
                &["ifconfig", iface, "up"],
                Elevation::Required,
                2,
            ),
        ],
        (RunningOs::Macos, Action::FlushDns) => vec![
            s(
                "Vaciando la caché de consultas (dscacheutil -flushcache)",
                &["dscacheutil", "-flushcache"],
                Elevation::Required,
                0,
            ),
            s(
                "Reiniciando el resolvedor mDNS (killall -HUP mDNSResponder)",
                &["killall", "-HUP", "mDNSResponder"],
                Elevation::Required,
                1,
            ),
        ],
        (RunningOs::Macos, Action::DeepReset) => vec![
            s(
                format!("Apagando la interfaz {iface} (ifconfig {iface} down)"),
                &["ifconfig", iface, "down"],
                Elevation::Required,
                3,
            ),
            s(
                "Vaciando la caché de consultas (dscacheutil -flushcache)",
                &["dscacheutil", "-flushcache"],
                Elevation::Required,
                0,
            ),
            s(
                "Reiniciando el resolvedor mDNS (killall -HUP mDNSResponder)",
                &["killall", "-HUP", "mDNSResponder"],
                Elevation::Required,
                1,
            ),
            s(
                format!("Encendiendo la interfaz {iface} (ifconfig {iface} up)"),
                &["ifconfig", iface, "up"],
                Elevation::Required,
                2,
            ),
        ],
        (RunningOs::Linux, Action::RenewIp) => vec![
            s(
                "Desactivando la red gestionada (nmcli networking off)",
                &["nmcli", "networking", "off"],
                Elevation::Required,
                2,
            ),
            s(
                "Reactivando la red gestionada (nmcli networking on)",
                &["nmcli", "networking", "on"],
                Elevation::Required,
                3,
            ),
        ],
        (RunningOs::Linux, Action::FlushDns) => vec![s(
            "Vaciando la caché DNS (resolvectl flush-caches)",
            &["resolvectl", "flush-caches"],
            Elevation::Auto,
            0,
        )],
        (RunningOs::Linux, Action::DeepReset) => vec![
            s(
                "Desactivando la red (nmcli networking off)",
                &["nmcli", "networking", "off"],
                Elevation::Required,
                2,
            ),
            s(
                "Vaciando la caché DNS (resolvectl flush-caches)",
                &["resolvectl", "flush-caches"],
                Elevation::Auto,
                0,
            ),
            s(
                "Reactivando la red (nmcli networking on)",
                &["nmcli", "networking", "on"],
                Elevation::Required,
                3,
            ),
        ],
        _ => unreachable!("Plan no definido para esta combinación"),
    }
}

// ────────────────────────────────────────────── Logging ────

pub(crate) fn log(app: &AppHandle, level: &str, message: impl Into<String>) {
    let _ = app.emit(
        "log",
        LogEvent {
            level: level.to_string(),
            message: message.into(),
        },
    );
}

fn log_output(app: &AppHandle, output: &str) {
    for raw in output.lines() {
        let line = raw.trim_end();
        if !line.is_empty() {
            log(app, "out", line);
        }
    }
}

// ────────────────────────────────────────────── Primitivas de proceso ────

pub(crate) fn temp_path(prefix: &str, ext: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    env::temp_dir().join(format!("{prefix}_{}_{nanos:x}.{ext}", std::process::id()))
}

pub(crate) fn wait_with_timeout(child: &mut Child, secs: u64) -> Option<i32> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap_or(None) {
            return status.code();
        }
        if start.elapsed().as_secs() > secs {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Lanza un proceso con stdout+stderr redirigidos a un archivo temporal.
pub(crate) fn spawn_capture(parts: &[String], out_file: &Path) -> Result<Child, String> {
    let stdout_file = File::create(out_file)
        .map_err(|e| format!("No se pudo crear el archivo de salida: {e}"))?;
    let stderr_file = OpenOptions::new()
        .append(true)
        .open(out_file)
        .map_err(|e| format!("No se pudo abrir el archivo de salida: {e}"))?;

    let mut cmd = Command::new(&parts[0]);
    cmd.args(&parts[1..])
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd.spawn()
        .map_err(|e| format!("No se pudo iniciar '{}': {e}", parts[0]))
}

pub(crate) fn finish_capture(mut child: Child) -> Result<i32, String> {
    match wait_with_timeout(&mut child, CMD_TIMEOUT_SECS) {
        Some(code) => Ok(code),
        None => Err(format!("El comando agotó el tiempo límite ({CMD_TIMEOUT_SECS} s).")),
    }
}

pub(crate) fn read_output_file(out_file: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(mut f) = File::open(out_file) {
        use std::io::Read;
        let _ = f.read_to_end(&mut bytes);
    }
    let decoded = decode_console_output(&bytes);
    let _ = fs::remove_file(out_file);
    decoded
}

/// Decodifica la salida de consola de Windows. La redirección `> archivo`
/// escribe en el CODEPAGE de la consola (CP-850/CP-1252 en sistemas
/// español) — NO es UTF-8 válido. `read_to_string` fallaba silenciosamente
/// y devolvía cadena vacía: 0 dispositivos en el escaneo, gateway "no
/// detectado" y contraseñas Wi-Fi inexistentes en cualquier sistema no
/// inglés. Orden: BOM UTF-16 → UTF-8 → Latin-1 lossy (el ASCII de
/// IPs/MACs/valores siempre sobrevive; los acentos pueden perder tilde).
fn decode_console_output(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&utf16);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// Ejecuta un comando tal cual, capturando la salida y registrándola en la consola.
fn run_direct(app: &AppHandle, parts: &[String], out_file: &Path) -> Result<i32, String> {
    log(app, "cmd", format!("> {}", parts.join(" ")));
    let child = spawn_capture(parts, out_file)?;
    let code = finish_capture(child)?;
    log_output(app, &read_output_file(out_file));
    Ok(code)
}

/// Ejecuta sin registrar nada (para comandos internos, ej. detección de interfaz).
pub(crate) fn run_capture_silent(parts: &[&str], out_file: &Path) -> Result<i32, String> {
    let parts: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
    let child = spawn_capture(&parts, out_file)?;
    finish_capture(child)
}

// ────────────────────────────────────────────── Elevación de privilegios ────
//
// Los tres canales de elevación ejecutan la línea como administrador: si un
// argumento llega sin comillar, cmd/PowerShell/shell lo interpretan como
// sintaxis propia. De aquí sale el mismo escape que usan las tres rutas.

/// Argumento para un fichero .cmd de Windows.
///
/// Sin comillas los espacios parten el argumento (perfil real
/// `C:\Users\John Smith\...` rompe cualquier elevación con ruta temporal) y
/// los metacaracteres de cmd (`&`, `|`, `<`, `>`, `^`) se ejecutan como
/// comandos **elevados** tras el UAC. `%` se duplica porque en un .cmd
/// `%%` es el `%` literal (si no, cmd lo expande como variable de entorno).
pub(crate) fn cmd_quote(arg: &str) -> String {
    format!("\"{}\"", arg.replace('%', "%%").replace('"', "\\\""))
}

/// Línea única de un .cmd: comando comillado + redirección de salida.
pub(crate) fn elevated_cmd_line(parts: &[String], out: &Path) -> String {
    let cmd = parts
        .iter()
        .map(|p| cmd_quote(p))
        .collect::<Vec<_>>()
        .join(" ");
    format!("@{cmd} > {} 2>&1", cmd_quote(&out.display().to_string()))
}

/// Argumento entre comillas simples de PowerShell: `'` se duplica, que es
/// el único escape que PowerShell reconoce dentro de un literal `'...'`.
pub(crate) fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Script que relanza un .cmd vía UAC con las rutas ancladas como literales.
fn elevated_ps_script(batch: &Path, out: &Path) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'\r\n\
         try {{\r\n\
         \x20 $p = Start-Process -FilePath {} -Verb RunAs -Wait -PassThru -WindowStyle Hidden\r\n\
         \x20 exit $p.ExitCode\r\n\
         }} catch {{\r\n\
         \x20 ('ERROR: ' + $_.Exception.Message) | Out-File -FilePath {} -Encoding utf8 -Append\r\n\
         \x20 exit 1\r\n\
         }}\r\n",
        ps_quote(&batch.display().to_string()),
        ps_quote(&out.display().to_string()),
    )
}

/// Argumento anclado al shell de AppleScript: comillas simples alrededor y
/// `'` escapado como `'\''` (cierra, escape literal, reabre) — el único
/// escape que el shell no vuelve a interpretar. Así `$()`, backticks, `;`,
/// `&` y espacios quedan inertes aunque el comando corra como administrador.
pub(crate) fn sh_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

/// `do shell script ... with administrator privileges` con cada argumento
/// anclado al shell y el conjunto escapado para el literal de AppleScript
/// (comillas dobles y barras invertidas, en ese orden).
pub(crate) fn macos_elevated_script(parts: &[String]) -> String {
    let inner = parts
        .iter()
        .map(|p| sh_quote(p))
        .collect::<Vec<_>>()
        .join(" ");
    let escaped = inner.replace('\\', "\\\\").replace('"', "\\\"");
    format!("do shell script \"{escaped}\" with administrator privileges")
}

/// Windows: escribe un .cmd temporal y lo lanza elevado vía UAC
/// (Start-Process -Verb RunAs) mediante PowerShell con -File.
pub(crate) fn run_windows_elevated(
    app: &AppHandle,
    parts: &[String],
    out_file: &Path,
) -> Result<i32, String> {
    log(app, "cmd", format!("> (con UAC) {}", parts.join(" ")));
    log(
        app,
        "info",
        "Se abrirá el diálogo de Control de Cuentas de Usuario (UAC). Acepta la petición para continuar.",
    );

    let batch = temp_path("netfix_elev", "cmd");
    let ps_file = temp_path("netfix_elev", "ps1");

    let mut f = File::create(&batch).map_err(|e| e.to_string())?;
    writeln!(f, "{}", elevated_cmd_line(parts, out_file)).map_err(|e| e.to_string())?;
    writeln!(f, "@exit /b %errorlevel%").map_err(|e| e.to_string())?;
    drop(f);

    let script = elevated_ps_script(&batch, out_file);

    // Guardar el script como UTF-16LE con BOM para que PowerShell 5.1 lo lea bien.
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&ps_file, bytes).map_err(|e| e.to_string())?;

    let ps = env::var("SystemRoot")
        .map(|r| format!(r"{r}\System32\WindowsPowerShell\v1.0\powershell.exe"))
        .unwrap_or_else(|_| String::from("powershell.exe"));

    let mut full: Vec<String> = vec![ps];
    full.push(String::from("-NoProfile"));
    full.push(String::from("-NonInteractive"));
    full.push(String::from("-ExecutionPolicy"));
    full.push(String::from("Bypass"));
    full.push(String::from("-File"));
    full.push(ps_file.display().to_string());

    let child = spawn_capture(&full, out_file)
        .map_err(|e| format!("No se pudo iniciar PowerShell para la elevación: {e}"))?;
    let code = finish_capture(child)?;
    log_output(app, &read_output_file(out_file));

    let _ = fs::remove_file(&batch);
    let _ = fs::remove_file(&ps_file);
    Ok(code)
}

/// macOS: usa AppleScript "do shell script ... with administrator privileges",
/// que muestra el diálogo de contraseña del sistema.
fn run_macos_elevated(
    app: &AppHandle,
    parts: &[String],
    out_file: &Path,
) -> Result<i32, String> {
    log(
        app,
        "cmd",
        format!("> (con privilegios de admin) {}", parts.join(" ")),
    );
    log(
        app,
        "info",
        "Se solicitará la contraseña de administrador en el diálogo del sistema.",
    );

    let script = macos_elevated_script(parts);
    let mut full: Vec<String> = vec![String::from("osascript")];
    full.push(String::from("-e"));
    full.push(script);

    let child = spawn_capture(&full, out_file)?;
    let code = finish_capture(child)?;
    log_output(app, &read_output_file(out_file));
    Ok(code)
}

/// Linux: eleva con pkexec (polkit). pkexec exige rutas absolutas.
fn run_linux_elevated(
    app: &AppHandle,
    parts: &[String],
    out_file: &Path,
) -> Result<i32, String> {
    let pkexec = resolve_bin("pkexec").ok_or_else(|| {
        String::from(
            "pkexec (polkit) no está disponible en este sistema. Instala polkit o ejecuta NetFix con privilegios de administrador.",
        )
    })?;
    let bin = resolve_bin(&parts[0]).ok_or_else(|| {
        format!("No se encontró el comando '{}' en las rutas estándar.", parts[0])
    })?;

    log(
        app,
        "cmd",
        format!("> (con polkit) {} {}", bin, parts[1..].join(" ")),
    );
    log(
        app,
        "info",
        "Se solicitará autenticación en el diálogo de polkit.",
    );

    let mut full: Vec<String> = vec![pkexec, bin];
    full.extend(parts[1..].iter().cloned());

    let child = spawn_capture(&full, out_file)?;
    let code = finish_capture(child)?;
    log_output(app, &read_output_file(out_file));
    Ok(code)
}

fn resolve_bin(name: &str) -> Option<String> {
    for base in ["/usr/bin", "/bin", "/usr/sbin", "/sbin", "/usr/local/bin"] {
        let p = format!("{base}/{name}");
        if Path::new(&p).exists() {
            return Some(p);
        }
    }
    None
}

// ────────────────────────────────────────────── Ejecución de pasos ────

fn execute(app: &AppHandle, os: RunningOs, step: &Step) -> Result<(), String> {
    let code = match step.elevation {
        Elevation::None => {
            let out = temp_path("netfix_out", "log");
            run_direct(app, &step.cmd, &out)?
        }
        Elevation::Required => {
            let out = temp_path("netfix_out", "log");
            match os {
                RunningOs::Windows => run_windows_elevated(app, &step.cmd, &out)?,
                RunningOs::Macos => run_macos_elevated(app, &step.cmd, &out)?,
                RunningOs::Linux => run_linux_elevated(app, &step.cmd, &out)?,
                RunningOs::Other => unreachable!(),
            }
        }
        Elevation::Auto => {
            let out1 = temp_path("netfix_out", "log");
            let direct = run_direct(app, &step.cmd, &out1);
            match direct {
                Ok(0) => 0,
                _ => {
                    log(
                        app,
                        "warn",
                        "Sin privilegios no fue suficiente; reintentando con elevación…",
                    );
                    let out2 = temp_path("netfix_out", "log");
                    match os {
                        RunningOs::Windows => run_windows_elevated(app, &step.cmd, &out2)?,
                        RunningOs::Macos => run_macos_elevated(app, &step.cmd, &out2)?,
                        RunningOs::Linux => run_linux_elevated(app, &step.cmd, &out2)?,
                        RunningOs::Other => unreachable!(),
                    }
                }
            }
        }
    };

    if code == 0 {
        Ok(())
    } else {
        Err(format!("El comando terminó con código de error {code}"))
    }
}

// ────────────────────────────────────────────── Detección de entorno ────

/// Detección de la interfaz de red por defecto en macOS (en0 como respaldo).
fn mac_default_iface() -> String {
    let out = temp_path("netfix_route", "log");
    if let Ok(code) = run_capture_silent(&["route", "-n", "get", "default"], &out) {
        if code == 0 {
            let content = read_output_file(&out);
            for line in content.lines() {
                if let Some(v) = line.trim().strip_prefix("interface:") {
                    let v = v.trim();
                    if !v.is_empty() {
                        return v.to_string();
                    }
                }
            }
            return String::from("en0");
        }
    }
    String::from("en0")
}

fn windows_version() -> String {
    let out = temp_path("netfix_ver", "log");
    if let Ok(0) = run_capture_silent(&["cmd", "/c", "ver"], &out) {
        let content = read_output_file(&out);
        for line in content.lines() {
            let t = line.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::from("Windows")
}

fn macos_version() -> String {
    let out = temp_path("netfix_sw", "log");
    if let Ok(0) = run_capture_silent(&["sw_vers", "-productVersion"], &out) {
        let v = read_output_file(&out).trim().to_string();
        if !v.is_empty() {
            return format!("macOS {v}");
        }
    }
    String::from("macOS")
}

fn linux_pretty_name() -> String {
    if let Ok(contents) = fs::read_to_string("/etc/os-release") {
        for line in contents.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
        }
    }
    String::from("Linux")
}

// ────────────────────────────────────────────── Comandos Tauri ────

#[tauri::command]
pub fn get_os_info() -> OsInfo {
    let os = RunningOs::detect();
    let (name, detail) = match os {
        RunningOs::Windows => ("Windows".to_string(), windows_version()),
        RunningOs::Macos => ("macOS".to_string(), macos_version()),
        RunningOs::Linux => ("Linux".to_string(), linux_pretty_name()),
        RunningOs::Other => ("Otro".to_string(), "No soportado".to_string()),
    };
    // Hostname para el informe de diagnostico (soporte pregunta "de que
    // maquina es"): COMPUTERNAME en Windows, HOSTNAME en unix. Vacio si el
    // entorno no lo trae (launchd/GUI sin shell) — el informe lo omite.
    let hostname = env::var("COMPUTERNAME")
        .or_else(|_| env::var("HOSTNAME"))
        .unwrap_or_default();
    OsInfo { name, detail, hostname }
}

/// Ejecuta una acción completa (plan de pasos) emitiendo logs a la UI.
pub fn run_action(app: &AppHandle, action: Action) -> Result<Summary, String> {
    let os = RunningOs::detect();
    if matches!(os, RunningOs::Other) {
        log(
            app,
            "error",
            "Sistema operativo no soportado. NetFix funciona en Windows, macOS y Linux.",
        );
        return Err("Sistema operativo no soportado".into());
    }

    let iface = if os == RunningOs::Macos {
        mac_default_iface()
    } else {
        String::from("")
    };
    let steps = plan(os, action, &iface);
    let start = Instant::now();

    log(
        app,
        "info",
        format!("=== {} · ejecutándose en {} ===", action.label(), os.display()),
    );

    let mut steps_ok = 0usize;
    let mut steps_failed = 0usize;

    for (i, step) in steps.iter().enumerate() {
        log(app, "info", format!("[{}/{}] {}", i + 1, steps.len(), step.title));
        match execute(app, os, step) {
            Ok(()) => {
                steps_ok += 1;
                log(app, "success", format!("✓ {}. OK", step.title));
            }
            Err(e) => {
                steps_failed += 1;
                log(app, "error", format!("✗ {}. {e}", step.title));
                log(app, "error", "Se detiene la ejecución de los pasos restantes.");
                break;
            }
        }
        if step.settle > Duration::ZERO {
            thread::sleep(step.settle);
        }
    }

    if steps_failed == 0 {
        log(app, "success", "Operación completada con éxito.");
        if os == RunningOs::Windows && matches!(action, Action::DeepReset) {
            log(
                app,
                "info",
                "Consejo: reinicia el equipo para que los cambios de Winsock/TCP/IP se apliquen por completo.",
            );
        }
    } else {
        log(
            app,
            "error",
            "Operación finalizada con errores. Revisa la consola para más detalles.",
        );
    }

    Ok(Summary {
        action: format!("{:?}", action),
        ok: steps_failed == 0,
        steps_ok,
        steps_failed,
        elapsed_ms: start.elapsed().as_millis(),
    })
}

#[tauri::command]
pub fn net_action(app: AppHandle, action: Action) -> Result<Summary, String> {
    run_action(&app, action)
}

#[tauri::command]
pub fn clear_dns_cache(app: AppHandle) -> Result<Summary, String> {
    log(&app, "info", format!("=== {} ===", tr("Limpiar caché DNS", "Flush DNS cache")));
    run_action(&app, Action::FlushDns)
}

/// Guarda un archivo de exportación (CSV/TXT generado por la UI)
/// en la carpeta Descargas del usuario y devuelve la ruta completa.
#[tauri::command]
pub fn save_export(app: AppHandle, filename: String, contents: String) -> Result<String, String> {
    let safe: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .collect();
    if safe.is_empty() {
        return Err("Nombre de archivo inválido.".into());
    }
    let home = env::var("USERPROFILE")
        .or_else(|_| env::var("HOME"))
        .map_err(|_| "No se pudo determinar la carpeta del usuario".to_string())?;
    let downloads = PathBuf::from(&home).join("Downloads");
    let dir = if downloads.exists() {
        downloads
    } else {
        PathBuf::from(&home)
    };
    let dest = dir.join(&safe);
    fs::write(&dest, &contents).map_err(|e| format!("No se pudo escribir el archivo: {e}"))?;
    let shown = dest.display().to_string();
    log(&app, "success", format!("{}: {shown}", tr("Exportado", "Exported")));
    Ok(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_console_output_cp850_no_vacio() {
        // CP-850 (consola es): 'á' = 0xA0 no es UTF-8 valido. Antes,
        // read_to_string devolvia vacio silenciosamente (0 dispositivos,
        // gateway no detectado, password inexistente). El fallback Latin-1
        // conserva el ASCII de IPs/MACs/valores.
        let bytes: Vec<u8> = b"  192.168.100.1         f4-b0-ff-6f-83-c0     din\xA0mico\r\nPuerta de enlace predeterminada . . . : 192.168.100.1\r\n".to_vec();
        let out = decode_console_output(&bytes);
        assert!(out.contains("192.168.100.1"), "salida: {out}");
        assert!(out.contains("f4-b0-ff-6f-83-c0"), "salida: {out}");
        assert!(out.contains("Puerta de enlace predeterminada"), "salida: {out}");
        assert!(!out.is_empty());
    }

    #[test]
    fn decode_console_output_utf8_y_utf16() {
        assert_eq!(decode_console_output("hola ñ".as_bytes()), "hola ñ");
        let mut utf16: Vec<u8> = vec![0xFF, 0xFE];
        for unit in "Hola ñ".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_console_output(&utf16), "Hola ñ");
    }

    #[test]
    fn cmd_quote_ancla_espacios_y_neutraliza_metacaracteres() {
        assert_eq!(
            cmd_quote("C:\\Users\\John Smith\\fix.ps1"),
            "\"C:\\Users\\John Smith\\fix.ps1\""
        );
        // `&` queda dentro de comillas: cmd no lo interpreta como separador.
        assert_eq!(cmd_quote("x&echo pwned"), "\"x&echo pwned\"");
        // En un .cmd, %% es el % literal (si no, cmd expande la variable).
        assert_eq!(cmd_quote("%PATH%"), "\"%%PATH%%\"");
        assert_eq!(cmd_quote("say \"hi\""), "\"say \\\"hi\\\"\"");
    }

    #[test]
    fn elevated_cmd_line_comilla_comando_y_redireccion() {
        let parts: Vec<String> = ["powershell", "-Command", "Write-Output 'A&B'"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let line = elevated_cmd_line(&parts, Path::new("C:\\Users\\John Smith\\out.log"));
        assert_eq!(
            line,
            "@\"powershell\" \"-Command\" \"Write-Output 'A&B'\" \
             > \"C:\\Users\\John Smith\\out.log\" 2>&1"
        );
    }

    #[test]
    fn ps_quote_duplica_comillas_simples() {
        assert_eq!(
            ps_quote("C:\\Users\\O'Brien\\fix.ps1"),
            "'C:\\Users\\O''Brien\\fix.ps1'"
        );
        assert_eq!(ps_quote("1.1.1.1"), "'1.1.1.1'");
    }

    #[test]
    fn macos_elevated_script_ancla_todo_al_shell() {
        // Anclados por comillas simples: $() y backticks no se evaluan,
        // aunque el comando corra con privilegios de administrador.
        let script = macos_elevated_script(&["ifconfig".into(), "$(reboot)".into()]);
        assert!(
            script.contains("'$(reboot)'"),
            "el argumento debe ir anclado: {script}"
        );
        assert!(
            !script.contains("$(reboot)\""),
            "no debe quedar $() fuera de comillas: {script}"
        );
        assert!(script.starts_with("do shell script \""));
        assert!(script.ends_with("\" with administrator privileges"));

        // Comilla simple -> '\'' -> escapada tambien para el literal de
        // AppleScript (barra invertida doble).
        let quoted = macos_elevated_script(&["echo".into(), "it's".into()]);
        assert!(
            quoted.contains("'echo' 'it'\\\\''s'"),
            "comilla simple escapada para AppleScript: {quoted}"
        );

        // Espacios y comillas dobles del argumento viajan literales.
        let spaced = macos_elevated_script(&["echo".into(), "a b\"c".into()]);
        assert!(spaced.contains("'a b\\\"c'"), "script: {spaced}");
    }

    /// Ejecuta de verdad la línea que escribe run_windows_elevated: la
    /// ruta con espacios (perfil `John Smith`) la rompía y el `&` de un
    /// argumento se ejecutaba como comando elevado.
    #[cfg(windows)]
    #[test]
    fn elevated_cmd_line_se_ejecuta_con_espacios_sin_inyectar() {
        let dir = env::temp_dir().join("netfix elev test");
        fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out log.txt");
        let _ = fs::remove_file(&out);

        let parts: Vec<String> = ["powershell", "-NoProfile", "-Command", "Write-Output 'A&B'"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let line = elevated_cmd_line(&parts, &out);
        let bat = dir.join("linea.cmd");
        fs::write(&bat, format!("{line}\r\n")).unwrap();

        let status = Command::new("cmd")
            .args(["/C", &bat.display().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("no se pudo ejecutar cmd /C");
        assert!(status.success(), "el .cmd debia ejecutarse: {line}");

        let got = fs::read_to_string(&out).unwrap_or_default();
        assert!(
            got.contains("A&B"),
            "el & debia llegar literal a powershell, salida: {got:?} (line: {line})"
        );
        assert!(
            !got.to_uppercase().contains("INJECTED"),
            "no debe haber inyeccion: {got:?}"
        );
    }
}