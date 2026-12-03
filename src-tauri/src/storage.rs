//! Salud de almacenamiento (S.M.A.R.T.) por plataforma.
//!
//! La primera causa de "mi PC va lento / se apaga solo" es un disco muriendo,
//! y el usuario no tiene forma nativa y amigable de verlo. NetFix lo muestra
//! junto al resto del diagnóstico:
//!
//! - Windows: `Get-PhysicalDisk` (Space/Storage module, disponible desde
//!   Windows 8). `HealthStatus` es `Healthy` / `Warning` / `Unhealthy`.
//! - macOS: `diskutil info -all`, campo `SMART Status` (`Verified` /
//!   `Failing`), localizado en el idioma del sistema.
//! - Linux: sin implementación (NetFix no distribuye builds Linux).
//!
//! Los parsers son puros y se testean con salidas reales capturadas.

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

#[derive(Serialize)]
pub struct DiskHealth {
    pub name: String,
    /// SSD / HDD / Unspecified (None si no se reporta).
    pub media: Option<String>,
    /// Código estable para que el frontend etiquete en ES/EN:
    /// "ok" | "warning" | "failing" | "unknown" | "unsupported"
    pub status: String,
    pub size_gb: Option<f64>,
}

#[tauri::command]
pub fn disk_health() -> Result<Vec<DiskHealth>, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_disks(),
        RunningOs::Macos => macos_disks(),
        _ => Err(tr(
            "Salud de discos no disponible en este sistema.",
            "Disk health is not available on this OS.",
        )
        .to_string()),
    }
}

/// Windows: Get-PhysicalDisk via script temporal (.ps1 UTF-16, mismo patrón
/// que qos.rs). `-InputObject @(...)` conserva el array aunque haya 1 solo
/// disco (en PS 5.1 el pipeline lo colapsa y el parser tendría dos formas).
fn windows_disks() -> Result<Vec<DiskHealth>, String> {
    let ps = crate::net_ops::temp_path("netfix_disk", "ps1");
    let script = windows_disk_script();
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&ps, bytes).map_err(|e| e.to_string())?;

    let out = temp_path("netfix_disk", "json");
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
            "No se pudo consultar Get-PhysicalDisk.",
            "Could not query Get-PhysicalDisk.",
        )
        .to_string());
    }
    Ok(parse_physical_disk_json(&content))
}

fn windows_disk_script() -> String {
    r#"
$ErrorActionPreference = 'SilentlyContinue'
$disks = Get-PhysicalDisk | Sort-Object DeviceId
$result = @()
foreach ($d in $disks) {
    $sizeGB = $null
    if ($d.Size) { $sizeGB = [math]::Round($d.Size / 1GB, 1) }
    $result += [PSCustomObject]@{
        name = $d.FriendlyName
        media = [string]$d.MediaType
        status = [string]$d.HealthStatus
        size_gb = $sizeGB
    }
}
ConvertTo-Json -InputObject @($result) -Compress
"#
    .to_string()
}

/// macOS: `diskutil info -all` (todo el stack de discos en una pasada).
fn macos_disks() -> Result<Vec<DiskHealth>, String> {
    let out = temp_path("netfix_diskutil", "log");
    let code = run_capture_silent(&["diskutil", "info", "-all"], &out);
    let content = read_output_file(&out);
    if code.is_err() || content.trim().is_empty() {
        return Err(tr(
            "No se pudo consultar diskutil.",
            "Could not query diskutil.",
        )
        .to_string());
    }
    Ok(parse_diskutil_info_all(&content))
}

/// Normaliza el HealthStatus/SMART crudo a código estable.
/// Acepta ES/EN (diskutil sale localizado) y valores futuros caen en
/// "unknown" sin romper: anti-obsolescencia.
pub fn health_level(raw: &str) -> &'static str {
    let low = raw.to_lowercase();
    // "unhealthy" contiene "healthy": evaluar los peores primero.
    if low.contains("unhealthy") || low.contains("failing") || low.contains("fallando") {
        "failing"
    } else if low.contains("healthy") || low.contains("verified") || low.contains("verificado") {
        "ok"
    } else if low.contains("warning") || low.contains("advertencia") {
        "warning"
    } else {
        "unknown"
    }
}

/// `Get-PhysicalDisk | ConvertTo-Json -InputObject @(...) -Compress`:
/// array de objetos, o un objeto solo si un wrapper viejo colapsó el array.
/// JSON vacío/roto = sin discos reportados (la UI muestra el estado).
pub fn parse_physical_disk_json(content: &str) -> Vec<DiskHealth> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let value: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => return vec![DiskHealth {
            name: String::new(),
            media: None,
            status: "unknown".into(),
            size_gb: None,
        }],
    };
    let items: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for it in items {
        let raw_status = it.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let media = it
            .get("media")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unspecified"));
        let size_gb = it
            .get("size_gb")
            .and_then(|v| v.as_f64())
            .filter(|s| *s > 0.0);
        out.push(DiskHealth {
            name: it
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            media,
            status: health_level(raw_status).into(),
            size_gb,
        });
    }
    out
}

/// Parser de `diskutil info -all`: cada bloque de disco empieza en
/// `Device Identifier:` / `Device / Media Name:` y el SMART en
/// `SMART Status:` (ES: `Estado S.M.A.R.T.:`). `Disk Size:` trae
/// "500.11 GB (500107862016 Bytes)".
pub fn parse_diskutil_info_all(content: &str) -> Vec<DiskHealth> {
    let mut out: Vec<DiskHealth> = Vec::new();
    let mut current_name = String::new();
    let mut current_status = String::new();
    let mut current_size: Option<f64> = None;
    let mut saw_any = false;

    let flush = |out: &mut Vec<DiskHealth>, name: &str, status: &str, size: Option<f64>| {
        if !name.is_empty() || !status.is_empty() {
            out.push(DiskHealth {
                name: name.to_string(),
                media: None,
                status: if status.is_empty() { "unknown" } else { health_level(status) }.into(),
                size_gb: size,
            });
        }
    };

    for line in content.lines() {
        let l = line.trim();
        if l.starts_with("Device Identifier:") {
            saw_any = true;
            flush(&mut out, &current_name, &current_status, current_size);
            current_name = l.trim_start_matches("Device Identifier:").trim().to_string();
            current_status.clear();
            current_size = None;
        } else if l.starts_with("Device / Media Name:") && current_name.is_empty() {
            current_name = l.trim_start_matches("Device / Media Name:").trim().to_string();
        } else if l.starts_with("SMART Status:") || l.starts_with("Estado S.M.A.R.T.:") {
            current_status = l
                .trim_start_matches("SMART Status:")
                .trim_start_matches("Estado S.M.A.R.T.:")
                .trim()
                .to_string();
        } else if l.starts_with("Disk Size:") || l.starts_with("Tamaño del disco:") {
            // "500.11 GB (500107862016 Bytes)" -> 500.11
            let raw = l.trim_start_matches("Disk Size:").trim_start_matches("Tamaño del disco:").trim();
            let num: String = raw
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                .collect();
            if !num.is_empty() {
                current_size = num.replace(',', ".").parse::<f64>().ok();
            }
        }
    }
    if saw_any {
        flush(&mut out, &current_name, &current_status, current_size);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_level_maps_real_values() {
        assert_eq!(health_level("Healthy"), "ok");
        assert_eq!(health_level("Verified"), "ok");
        assert_eq!(health_level("Verificado"), "ok");
        assert_eq!(health_level("Unhealthy"), "failing");
        assert_eq!(health_level("Failing"), "failing");
        assert_eq!(health_level("Fallando"), "failing");
        assert_eq!(health_level("Warning"), "warning");
        assert_eq!(health_level("Not Supported"), "unknown");
        assert_eq!(health_level(""), "unknown");
    }

    #[test]
    fn parse_physical_disk_array() {
        let json = r#"[{"name":"Samsung SSD 970","media":"SSD","status":"Healthy","size_gb":476.9},
                        {"name":"WDC WD10EZEX","media":"HDD","status":"Warning","size_gb":931.5}]"#;
        let disks = parse_physical_disk_json(json);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].name, "Samsung SSD 970");
        assert_eq!(disks[0].status, "ok");
        assert_eq!(disks[0].media.as_deref(), Some("SSD"));
        assert_eq!(disks[0].size_gb, Some(476.9));
        assert_eq!(disks[1].status, "warning");
    }

    #[test]
    fn parse_physical_disk_single_object() {
        let json = r#"{"name":"SanDisk Ultra","media":"SSD","status":"Unhealthy","size_gb":119.2}"#;
        let disks = parse_physical_disk_json(json);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].status, "failing");
    }

    #[test]
    fn parse_physical_disk_garbage_is_unknown_not_crash() {
        let disks = parse_physical_disk_json("nada que ver");
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].status, "unknown");
        assert!(parse_physical_disk_json("").is_empty());
    }

    #[test]
    fn parse_diskutil_verified_en() {
        let out = "\
****************************************
Device Identifier:         disk0
Device Node:              /dev/disk0
Whole:                    Yes
Device / Media Name:      APPLE SSD AP0512N
Disk Size:                500.28 GB (500277790720 Bytes)
SMART Status:             Verified
";
        let disks = parse_diskutil_info_all(out);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].name, "disk0");
        assert_eq!(disks[0].status, "ok");
        assert_eq!(disks[0].size_gb, Some(500.28));
    }

    #[test]
    fn parse_diskutil_failing_es() {
        let out = "\
Device Identifier:         disk1
Tamaño del disco:         120.5 GB (120522854400 Bytes)
Estado S.M.A.R.T.:        Fallando
";
        let disks = parse_diskutil_info_all(out);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].status, "failing");
        assert_eq!(disks[0].size_gb, Some(120.5));
    }

    #[test]
    fn parse_diskutil_multiple_and_unsupported() {
        let out = "\
Device Identifier:        disk0
SMART Status:             Verified

Device Identifier:        disk1s1
Disk Size:                499.9 GB (499898896384 Bytes)
SMART Status:             Not Supported
";
        let disks = parse_diskutil_info_all(out);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].status, "ok");
        assert_eq!(disks[1].status, "unknown");
        assert!(disks[1].size_gb.is_some());
    }

    #[test]
    fn parse_diskutil_empty() {
        assert!(parse_diskutil_info_all("").is_empty());
    }
}
