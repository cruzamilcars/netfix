//! Salud de batería por plataforma.
//!
//! "Mi laptop dura muy poco" casi siempre es degradación de batería
//! (capacidad real vs. diseño, ciclos) y el usuario no tiene forma nativa
//! amigable de verlo:
//!
//! - Windows: WMI `root\wmi` — `BatteryStaticData.DesignedCapacity`,
//!   `BatteryFullChargedCapacity.FullChargedCapacity`,
//!   `BatteryCycleCount.CycleCount` (mWh). Vía PowerShell + CIM
//!   (disponible desde Windows 8; no requiere admin).
//! - macOS: `system_profiler -json SPPowerDataType` — `cycle_count`,
//!   `condition` ("Normal" / "Service Recommended", localizado),
//!   `max_capacity` / `design_capacity` (mAh).
//! - Sin batería (desktop) o clase ausente: `present: false` — no es error.
//!
//! Los parsers son puros y se testean con salidas reales capturadas.

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

#[derive(Serialize)]
pub struct BatteryHealth {
    /// false = sin batería detectada (desktop o clase WMI ausente).
    pub present: bool,
    /// Código estable para que el frontend etiquete en ES/EN:
    /// "ok" | "degraded" | "critical" | "unknown"
    pub status: String,
    /// Capacidad real / diseño en % (None si el SO no la reporta).
    pub health_percent: Option<u32>,
    pub cycle_count: Option<u32>,
    /// Capacidad de diseño (mWh Windows, mAh macOS) si se reporta.
    pub design_capacity: Option<u32>,
    /// Capacidad plena actual (misma unidad que design si viene).
    pub full_capacity: Option<u32>,
}

fn missing_battery() -> BatteryHealth {
    BatteryHealth {
        present: false,
        status: "unknown".into(),
        health_percent: None,
        cycle_count: None,
        design_capacity: None,
        full_capacity: None,
    }
}

#[tauri::command]
pub fn battery_health() -> Result<BatteryHealth, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_battery(),
        RunningOs::Macos => macos_battery(),
        _ => Err(tr(
            "Salud de batería no disponible en este sistema.",
            "Battery health is not available on this OS.",
        )
        .to_string()),
    }
}

/// Windows: CIM via script temporal (.ps1 UTF-16, mismo patrón que qos.rs).
fn windows_battery() -> Result<BatteryHealth, String> {
    let ps = temp_path("netfix_bat", "ps1");
    let script = windows_battery_script();
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_bat", "json");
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
            "No se pudo consultar la batería vía WMI.",
            "Could not query the battery via WMI.",
        )
        .to_string());
    }
    Ok(parse_windows_battery_json(&content))
}

fn windows_battery_script() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$designed = (Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData | Select-Object -First 1).DesignedCapacity
$full = (Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity | Select-Object -First 1).FullChargedCapacity
$cycles = (Get-CimInstance -Namespace root\wmi -ClassName BatteryCycleCount | Select-Object -First 1).CycleCount
[PSCustomObject]@{
    designed = $designed
    full = $full
    cycles = $cycles
} | ConvertTo-Json -Compress
"#
    .to_string()
}

/// macOS: `system_profiler -json SPPowerDataType`. Estructura real:
/// `{"SP Power DataType": {"batteries": [{cycle_count, condition,
/// "max_capacity", "design_capacity", ...}]}}`. `condition` sale
/// localizado ("Normal" / "Service Recommended" / ES equivalentes).
fn macos_battery() -> Result<BatteryHealth, String> {
    let out = temp_path("netfix_sysprof", "json");
    let code = run_capture_silent(&["system_profiler", "-json", "SPPowerDataType"], &out);
    let content = read_output_file(&out);
    if code.is_err() || content.trim().is_empty() {
        return Err(tr(
            "No se pudo consultar system_profiler.",
            "Could not query system_profiler.",
        )
        .to_string());
    }
    Ok(parse_system_profiler_battery(&content))
}

/// Calcula el estado desde capacidad real vs diseño.
/// Umbral conservador: >=80% ok (Apple considera "Normal" desde ~80%),
/// >=60% degradada, <60% crítica. Valores absurdos (>110% o <=0) caen en
/// unknown sin romper: anti-obsolescencia.
pub fn battery_status(health_percent: Option<u32>) -> &'static str {
    match health_percent {
        Some(h) if (1..=110).contains(&h) => {
            if h >= 80 {
                "ok"
            } else if h >= 60 {
                "degraded"
            } else {
                "critical"
            }
        }
        _ => "unknown",
    }

}

fn pct(full: Option<u32>, designed: Option<u32>) -> Option<u32> {
    let (f, d) = match (full, designed) {
        (Some(f), Some(d)) if d > 0 && f > 0 => (f as f64, d as f64),
        _ => return None,
    };
    Some(((f / d) * 100.0).round() as u32)
}

/// `{"designed":58820,"full":43210,"cycles":342}` (PS 5.1 colapsa el
/// singleton a objeto; valores ausentes llegan como null).
pub fn parse_windows_battery_json(content: &str) -> BatteryHealth {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return missing_battery();
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return missing_battery();
    };
    let designed = value
        .get("designed")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .map(|v| v as u32);
    let full = value
        .get("full")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .map(|v| v as u32);
    let cycles = value
        .get("cycles")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    if designed.is_none() && full.is_none() {
        return missing_battery();
    }
    let health = pct(full, designed);
    BatteryHealth {
        present: true,
        status: battery_status(health).into(),
        health_percent: health,
        cycle_count: cycles,
        design_capacity: designed,
        full_capacity: full,
    }
}

pub fn parse_system_profiler_battery(content: &str) -> BatteryHealth {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return missing_battery();
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return missing_battery();
    };
    let Some(batteries) = value
        .get("SP Power DataType")
        .and_then(|v| v.get("batteries"))
        .and_then(|v| v.as_array())
    else {
        return missing_battery();
    };
    let Some(bat) = batteries.first() else {
        return missing_battery();
    };
    let cycles = bat.get("cycle_count").and_then(|v| v.as_u64()).map(|v| v as u32);
    let design = bat
        .get("design_capacity")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .map(|v| v as u32);
    let full = bat
        .get("max_capacity")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .map(|v| v as u32);
    let health = pct(full, design);
    let mut battery = BatteryHealth {
        present: true,
        status: battery_status(health).into(),
        health_percent: health,
        cycle_count: cycles,
        design_capacity: design,
        full_capacity: full,
    };
    // Sin capacidades el SO igual reporta condición cruda ("Service
    // Recommended"): si mapea a degradada, manda sobre ok/unknown.
    if let Some(cond) = bat.get("condition").and_then(|v| v.as_str()) {
        let level = mac_condition_level(cond);
        if (battery.status == "ok" || battery.status == "unknown") && level != "ok" {
            battery.status = level.into();
        }
    }
    battery
}

/// `condition` crudo (localizado) -> código estable. Acepta ES/EN.
fn mac_condition_level(cond: &str) -> &'static str {
    let low = cond.to_lowercase();
    if low.contains("service") || low.contains("replace") || low.contains("repar") {
        "degraded"
    } else if low.contains("normal") {
        "ok"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_status_thresholds() {
        assert_eq!(battery_status(Some(95)), "ok");
        assert_eq!(battery_status(Some(80)), "ok");
        assert_eq!(battery_status(Some(79)), "degraded");
        assert_eq!(battery_status(Some(60)), "degraded");
        assert_eq!(battery_status(Some(59)), "critical");
        assert_eq!(battery_status(Some(5)), "critical");
        assert_eq!(battery_status(None), "unknown");
        assert_eq!(battery_status(Some(0)), "unknown");
        // Valores absurdos del SO: no crashean, caen en unknown.
        assert_eq!(battery_status(Some(250)), "unknown");
    }

    #[test]
    fn parse_windows_battery_full() {
        let json = r#"{"designed":58820,"full":43210,"cycles":342}"#;
        let b = parse_windows_battery_json(json);
        assert!(b.present);
        assert_eq!(b.health_percent, Some(73));
        assert_eq!(b.status, "degraded");
        assert_eq!(b.cycle_count, Some(342));
        assert_eq!(b.design_capacity, Some(58820));
        assert_eq!(b.full_capacity, Some(43210));
    }

    #[test]
    fn parse_windows_battery_healthy() {
        let json = r#"{"designed":50000,"full":49500,"cycles":45}"#;
        let b = parse_windows_battery_json(json);
        assert_eq!(b.health_percent, Some(99));
        assert_eq!(b.status, "ok");
    }

    #[test]
    fn parse_windows_battery_absent_desktop() {
        // Desktop: clases WMI vacias -> nulls -> PS serializa {} o nulls.
        for json in [r#"{}"#, r#"{"designed":null,"full":null,"cycles":null}"#, ""] {
            let b = parse_windows_battery_json(json);
            assert!(!b.present, "json={json}");
            assert_eq!(b.status, "unknown");
        }
        let b = parse_windows_battery_json("nada que ver");
        assert!(!b.present);
    }

    #[test]
    fn parse_system_profiler_full() {
        let json = r#"{"SP Power DataType":{"batteries":[{
            "cycle_count":342,"condition":"Normal",
            "design_capacity":5088,"max_capacity":4200}]}}"#;
        let b = parse_system_profiler_battery(json);
        assert!(b.present);
        assert_eq!(b.health_percent, Some(83));
        assert_eq!(b.status, "ok");
        assert_eq!(b.cycle_count, Some(342));
    }

    #[test]
    fn parse_system_profiler_service_recommended() {
        // Sin capacidades utiles, la condicion cruda manda.
        let json = r#"{"SP Power DataType":{"batteries":[{
            "cycle_count":1200,"condition":"Service Recommended"}]}}"#;
        let b = parse_system_profiler_battery(json);
        assert!(b.present);
        assert_eq!(b.status, "degraded");
        assert_eq!(b.health_percent, None);
    }

    #[test]
    fn parse_system_profiler_localized_condition() {
        let json = r#"{"SP Power DataType":{"batteries":[{
            "cycle_count":900,"condition":"Reparación recomendada"}]}}"#;
        let b = parse_system_profiler_battery(json);
        assert_eq!(b.status, "degraded");
    }

    #[test]
    fn parse_system_profiler_absent() {
        for json in [r#"{"SP Power DataType":{}}"#, "nada", ""] {
            let b = parse_system_profiler_battery(json);
            assert!(!b.present, "json={json}");
        }
    }
}
