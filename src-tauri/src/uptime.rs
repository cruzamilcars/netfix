//! Uptime y reinicio pendiente (solo lectura).
//!
//! "¿Cuándo reinició esto por última vez?" y "¿tiene un reinicio esperando
//! que Windows me va a imponer?" son dos preguntas de disponibilidad que el
//! usuario no puede responder sin comandos. Windows (un script .ps1 →
//! JSON, mismo patrón que battery.rs):
//! - uptime: `Win32_OperatingSystem.LastBootUpTime` vs ahora
//! - reinicio pendiente: claves CBS\RebootPending, WindowsUpdate
//!   \RebootRequired y PendingFileRenameOperations (cualquiera presente =
//!   true; ninguna = false)
//! macOS: `sysctl -n kern.boottime` para el uptime; el reinicio pendiente
//! de softwareupdate no tiene lectura local fiable → null (unknown).

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

#[derive(Serialize)]
pub struct SystemUptime {
    /// Segundos desde el último arranque (None si no se pudo leer).
    pub uptime_seconds: Option<i64>,
    /// true = hay un reinicio esperando; false = ninguno; null = sin datos
    /// (macOS o lectura fallida). Nunca se inventa.
    pub reboot_pending: Option<bool>,
}

#[tauri::command]
pub fn system_uptime() -> Result<SystemUptime, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_uptime(),
        RunningOs::Macos => macos_uptime(),
        _ => Err(tr(
            "Uptime no disponible en este sistema.",
            "Uptime is not available on this OS.",
        )
        .to_string()),
    }
}

fn windows_uptime() -> Result<SystemUptime, String> {
    let ps = temp_path("netfix_uptime", "ps1");
    let script = windows_uptime_script();
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_uptime", "json");
    let ps_str = ps.to_string_lossy().to_string();
    let code = run_capture_silent(
        &[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            ps_str.as_str(),
        ],
        &out,
    );
    let _ = std::fs::remove_file(&ps);
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Err(tr(
            "No se pudo consultar el uptime.",
            "Could not query uptime.",
        )
        .to_string());
    }
    Ok(parse_windows_uptime_json(&content))
}

fn windows_uptime_script() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
$uptime = $null
if ($boot) { $uptime = [int]((Get-Date) - $boot).TotalSeconds }
$pending = $false
$known = $false
$paths = @(
  'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending',
  'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'
)
foreach ($p in $paths) {
  $known = $true
  if (Test-Path $p) { $pending = $true }
}
$sm = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations
$known = $true
if ($sm) { $pending = $true }
[PSCustomObject]@{
    uptime_seconds = $uptime
    reboot_pending = $(if ($known) { $pending } else { $null })
} | ConvertTo-Json -Compress
"#
    .to_string()
}

/// `{"uptime_seconds":172800,"reboot_pending":true}` (nulls cuando el SO no
/// lo reporta). Uptime negativo o absurdo (>10 años) → None, no inventar.
pub fn parse_windows_uptime_json(content: &str) -> SystemUptime {
    let trimmed = content.trim();
    let empty = SystemUptime { uptime_seconds: None, reboot_pending: None };
    if trimmed.is_empty() {
        return empty;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return empty;
    };
    let uptime = value
        .get("uptime_seconds")
        .and_then(|v| v.as_i64())
        .filter(|s| *s >= 0 && *s < 3650 * 86400);
    let pending = value.get("reboot_pending").and_then(|v| v.as_bool());
    SystemUptime { uptime_seconds: uptime, reboot_pending: pending }
}

/// `kern.boottime: { sec = 1734000000, usec = 0 } ...` → sec Unix.
pub fn parse_kern_boottime(content: &str) -> Option<i64> {
    let idx = content.find("sec =")?;
    let after = &content[idx + 6..];
    let num: String = after
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    num.parse::<i64>().ok()
}

fn macos_uptime() -> Result<SystemUptime, String> {
    let out = temp_path("netfix_boottime", "log");
    let code = run_capture_silent(&["sysctl", "-n", "kern.boottime"], &out);
    let content = read_output_file(&out);
    if code.is_err() || content.trim().is_empty() {
        return Err(tr(
            "No se pudo consultar kern.boottime.",
            "Could not query kern.boottime.",
        )
        .to_string());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let uptime = parse_kern_boottime(&content)
        .map(|boot| now - boot)
        .filter(|s| *s >= 0 && *s < 3650 * 86400);
    Ok(SystemUptime { uptime_seconds: uptime, reboot_pending: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_windows_uptime_basico() {
        let u = parse_windows_uptime_json(r#"{"uptime_seconds":172800,"reboot_pending":true}"#);
        assert_eq!(u.uptime_seconds, Some(172800));
        assert_eq!(u.reboot_pending, Some(true));
        let u2 = parse_windows_uptime_json(r#"{"uptime_seconds":3600,"reboot_pending":false}"#);
        assert_eq!(u2.reboot_pending, Some(false));
    }

    #[test]
    fn parse_windows_uptime_nulls_y_absurdos() {
        let u = parse_windows_uptime_json(r#"{"uptime_seconds":null,"reboot_pending":null}"#);
        assert_eq!(u.uptime_seconds, None);
        assert_eq!(u.reboot_pending, None);
        // Negativo o >10 anios: no inventar.
        assert_eq!(
            parse_windows_uptime_json(r#"{"uptime_seconds":-5,"reboot_pending":false}"#).uptime_seconds,
            None
        );
        assert_eq!(
            parse_windows_uptime_json(r#"{"uptime_seconds":999999999,"reboot_pending":false}"#).uptime_seconds,
            None
        );
        // Basura/vacio: todo None, sin crash.
        let g = parse_windows_uptime_json("nada");
        assert_eq!(g.uptime_seconds, None);
        assert_eq!(g.reboot_pending, None);
        assert_eq!(parse_windows_uptime_json("").uptime_seconds, None);
    }

    #[test]
    fn parse_kern_boottime_real() {
        let out = "kern.boottime: { sec = 1734000000, usec = 123456 } Wed Dec 11 2024\n";
        assert_eq!(parse_kern_boottime(out), Some(1734000000));
        assert_eq!(parse_kern_boottime("sysctl: unknown oid"), None);
        assert_eq!(parse_kern_boottime(""), None);
    }
}
