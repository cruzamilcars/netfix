//! Postura de seguridad local (solo lectura).
//!
//! "¿Está seguro mi PC?" es la pregunta de seguridad #1 del usuario
//! doméstico y hasta hoy NetFix no la respondía. Los patrones de ataque
//! dominantes (infostealers que desactivan la protección en tiempo real de
//! Defender para robar sesiones; RDP expuesto como puerta de ransomware;
//! SMBv1 heredado aún explotable; UAC silenciado) son todos visibles con
//! consultas locales de solo lectura:
//!
//! - Windows (un solo script .ps1 → JSON, mismo patrón que battery.rs):
//!   - Firewall por perfil: `Get-NetFirewallProfile` (Domain/Private/Public)
//!   - Defender en tiempo real: `Get-MpComputerStatus`
//!   - UAC: `EnableLUA` (HKLM Policies\System)
//!   - RDP: `fDenyTSConnections` (0 = RDP encendido = superficie de ataque)
//!   - SMBv1: `Get-SmbServerConfiguration` (requiere admin en algunos
//!     equipos → null → unknown, no es error)
//! - macOS: firewall `socketfilterfw --getglobalstate` y SIP `csrutil status`
//!
//! Códigos estables ("ok" | "risk" | "unknown") para que el frontend
//! etiquete en ES/EN. Los checks desconocidos se descartan sin romper:
//! anti-obsolescencia.

use serde::Serialize;

use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{
    log, read_output_file, run_capture_silent, run_windows_elevated, temp_path, RunningOs,
};

#[derive(Serialize)]
pub struct PostureCheck {
    /// Identificador estable ("firewall_domain", "defender_realtime", "uac",
    /// "rdp", "smb1", "firewall_macos", "sip"). El frontend lo etiqueta.
    pub id: String,
    /// "ok" | "risk" | "unknown"
    pub status: String,
}

#[tauri::command]
pub fn security_posture() -> Result<Vec<PostureCheck>, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_posture(),
        RunningOs::Macos => macos_posture(),
        _ => Err(tr(
            "Postura de seguridad no disponible en este sistema.",
            "Security posture is not available on this OS.",
        )
        .to_string()),
    }
}

fn windows_posture() -> Result<Vec<PostureCheck>, String> {
    let ps = temp_path("netfix_posture", "ps1");
    let script = windows_posture_script();
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_posture", "json");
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
            "No se pudo consultar la postura de seguridad.",
            "Could not query the security posture.",
        )
        .to_string());
    }
    Ok(parse_posture_json(&content))
}

fn windows_posture_script() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$out = @()
Get-NetFirewallProfile | ForEach-Object {
    $out += [PSCustomObject]@{
        id = 'firewall_' + $_.Name.ToLower()
        status = $(if ($_.Enabled) { 'ok' } else { 'risk' })
    }
}
$mp = Get-MpComputerStatus
if ($mp -and $null -ne $mp.RealTimeProtectionEnabled) {
    $out += [PSCustomObject]@{
        id = 'defender_realtime'
        status = $(if ($mp.RealTimeProtectionEnabled) { 'ok' } else { 'risk' })
    }
}
$uac = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System').EnableLUA
if ($null -ne $uac) {
    $out += [PSCustomObject]@{
        id = 'uac'
        status = $(if ($uac -eq 1) { 'ok' } else { 'risk' })
    }
}
$rdp = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System').fDenyTSConnections
if ($null -ne $rdp) {
    $out += [PSCustomObject]@{
        id = 'rdp'
        status = $(if ($rdp -eq 1) { 'ok' } else { 'risk' })
    }
}
$smb1 = (Get-SmbServerConfiguration).EnableSMB1Protocol
if ($null -ne $smb1) {
    $out += [PSCustomObject]@{
        id = 'smb1'
        status = $(if ($smb1) { 'risk' } else { 'ok' })
    }
}
ConvertTo-Json -InputObject @($out) -Compress
"#
    .to_string()
}

/// IDs legítimos (anti-obsolescencia: ids futuros/desconocidos se descartan
/// en vez de pasarse crudos a la UI; statuses inválidos → unknown).
const KNOWN_IDS: &[&str] = &[
    "firewall_domain",
    "firewall_private",
    "firewall_public",
    "defender_realtime",
    "uac",
    "rdp",
    "smb1",
    "firewall_macos",
    "sip",
];

pub fn parse_posture_json(content: &str) -> Vec<PostureCheck> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return Vec::new();
    };
    let items: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for it in items {
        let id = it
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !KNOWN_IDS.contains(&id.as_str()) {
            continue;
        }
        let raw = it.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let status = match raw {
            "ok" => "ok",
            "risk" => "risk",
            _ => "unknown",
        };
        out.push(PostureCheck { id, status: status.into() });
    }
    out
}

/// macOS: `socketfilterfw --getglobalstate` →
/// "Firewall is enabled. (State = 1)" (localizado en parte; el `State = N`
/// es estable).
pub fn parse_socketfilterfw_state(content: &str) -> Option<&'static str> {
    for line in content.lines() {
        if let Some(idx) = line.find("State") {
            let tail = &line[idx..];
            if tail.contains("= 1") {
                return Some("ok");
            }
            if tail.contains("= 0") {
                return Some("risk");
            }
        }
    }
    None
}

/// macOS: `csrutil status` → "System Integrity Protection status: enabled."
pub fn parse_csrutil_status(content: &str) -> Option<&'static str> {
    let low = content.to_lowercase();
    if low.contains("enabled") {
        Some("ok")
    } else if low.contains("disabled") {
        Some("risk")
    } else {
        None
    }
}

fn macos_posture() -> Result<Vec<PostureCheck>, String> {
    let mut out = Vec::new();

    let fw_out = temp_path("netfix_fw", "log");
    let fw_code = run_capture_silent(
        &[
            "/usr/libexec/ApplicationFirewall/socketfilterfw",
            "--getglobalstate",
        ],
        &fw_out,
    );
    let fw_content = read_output_file(&fw_out);
    if fw_code.is_ok() {
        if let Some(level) = parse_socketfilterfw_state(&fw_content) {
            out.push(PostureCheck { id: "firewall_macos".into(), status: level.into() });
        }
    }

    let sip_out = temp_path("netfix_sip", "log");
    let sip_code = run_capture_silent(&["csrutil", "status"], &sip_out);
    let sip_content = read_output_file(&sip_out);
    if sip_code.is_ok() {
        if let Some(level) = parse_csrutil_status(&sip_content) {
            out.push(PostureCheck { id: "sip".into(), status: level.into() });
        }
    }

    Ok(out)
}

/// Script PowerShell que corrige UN check en riesgo (Windows). Whitelist
/// cerrada: cualquier id fuera de la tabla -> None (nunca ejecutar texto
/// construido desde la UI).
pub fn posture_fix_script(id: &str) -> Option<&'static str> {
    Some(match id {
        "firewall_domain" => "Set-NetFirewallProfile -Profile Domain -Enabled True",
        "firewall_private" => "Set-NetFirewallProfile -Profile Private -Enabled True",
        "firewall_public" => "Set-NetFirewallProfile -Profile Public -Enabled True",
        "defender_realtime" => "Set-MpPreference -DisableRealtimeMonitoring $false",
        "uac" => "Set-ItemProperty -Path 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System' -Name EnableLUA -Value 1",
        "rdp" => "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Terminal Server' -Name fDenyTSConnections -Value 1",
        "smb1" => "Disable-SmbServerProtocol -EnableSMB1Protocol $false",
        _ => return None,
    })
}

/// Aplica la correccion de UN check en riesgo (Windows, via elevacion UAC
/// existente). macOS/Linux: no soportado (fallo honesto, sin mitad de
/// camino). El usuario confirma en la UI en dos pasos antes de llamar.
#[tauri::command]
pub fn posture_fix(app: AppHandle, check_id: String) -> Result<String, String> {
    let Some(cmdlet) = posture_fix_script(&check_id) else {
        return Err(tr(
            "Comprobacion no corregible.",
            "Check is not fixable.",
        )
        .to_string());
    };
    if RunningOs::detect() != RunningOs::Windows {
        return Err(tr(
            "Correcciones de postura solo disponibles en Windows.",
            "Posture fixes are only available on Windows.",
        )
        .to_string());
    }
    let ps = temp_path("netfix_posture_fix", "ps1");
    let script = format!("$ErrorActionPreference = 'Stop'\n{cmdlet}\nWrite-Output 'ok'\n");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;
    let out = temp_path("netfix_posture_fix", "log");
    let parts: Vec<String> = vec![
        "powershell".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        ps.to_string_lossy().to_string(),
    ];
    let code = run_windows_elevated(&app, &parts, &out);
    let _ = std::fs::remove_file(&ps);
    match code {
        Ok(0) => {
            log(
                &app,
                "success",
                format!("{}: {check_id}", tr("Postura corregida", "Posture fixed")),
            );
            Ok(check_id)
        }
        _ => Err(tr(
            "No se pudo aplicar la correccion (¿permiso denegado o Tamper Protection activa?).",
            "Could not apply the fix (permission denied or Tamper Protection on?).",
        )
        .to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posture_fix_script_whitelist() {
        // Cada check en riesgo de Windows tiene script; ids ajenos no.
        for id in ["firewall_domain", "firewall_private", "firewall_public", "defender_realtime", "uac", "rdp", "smb1"] {
            assert!(posture_fix_script(id).is_some(), "sin fix: {id}");
        }
        assert!(posture_fix_script("firewall_macos").is_none());
        assert!(posture_fix_script("sip").is_none());
        assert!(posture_fix_script("rm -rf /").is_none());
        assert!(posture_fix_script("").is_none());
        // Los scripts son comandos fijos conocidos, sin interpolacion.
        assert!(posture_fix_script("smb1").unwrap().contains("Disable-SmbServerProtocol"));
        assert!(posture_fix_script("rdp").unwrap().contains("fDenyTSConnections"));
    }

    #[test]
    fn parse_posture_array_full() {
        let json = r#"[{"id":"firewall_domain","status":"ok"},{"id":"firewall_private","status":"risk"},
                        {"id":"defender_realtime","status":"ok"},{"id":"uac","status":"ok"},
                        {"id":"rdp","status":"risk"},{"id":"smb1","status":"ok"}]"#;
        let checks = parse_posture_json(json);
        assert_eq!(checks.len(), 6);
        assert_eq!(checks[0].id, "firewall_domain");
        assert_eq!(checks[0].status, "ok");
        assert_eq!(checks[1].status, "risk");
        assert_eq!(checks[4].id, "rdp");
        assert_eq!(checks[4].status, "risk");
    }

    #[test]
    fn parse_posture_drops_unknown_and_bad_status() {
        // Id futuro y status invalido: descartados, no crashean ni pasan
        // crudos a la UI.
        let json = r#"[{"id":"firewall_domain","status":"ok"},
                        {"id":"new_future_check","status":"ok"},
                        {"id":"uac","status":"weird"}]"#;
        let checks = parse_posture_json(json);
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].id, "firewall_domain");
        assert_eq!(checks[1].id, "uac");
        assert_eq!(checks[1].status, "unknown");
    }

    #[test]
    fn parse_posture_single_object_and_garbage() {
        let checks = parse_posture_json(r#"{"id":"smb1","status":"risk"}"#);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].status, "risk");
        assert!(parse_posture_json("nada").is_empty());
        assert!(parse_posture_json("").is_empty());
    }

    #[test]
    fn parse_socketfilterfw_enabled_and_disabled() {
        assert_eq!(
            parse_socketfilterfw_state("Firewall is enabled. (State = 1)"),
            Some("ok")
        );
        assert_eq!(
            parse_socketfilterfw_state("Firewall is disabled. (State = 0)"),
            Some("risk")
        );
        assert_eq!(parse_socketfilterfw_state("Error"), None);
    }

    #[test]
    fn parse_csrutil_enabled_disabled() {
        assert_eq!(
            parse_csrutil_status("System Integrity Protection status: enabled."),
            Some("ok")
        );
        assert_eq!(
            parse_csrutil_status("System Integrity Protection status: disabled."),
            Some("risk")
        );
        assert_eq!(parse_csrutil_status("???"), None);
    }
}
