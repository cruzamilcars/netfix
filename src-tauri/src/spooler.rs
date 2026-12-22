//! Estado del spooler de impresión (solo lectura).
//!
//! El servicio de cola de impresión es una superficie de ataque histórica
//! (PrintNightmare y familia): si no imprimes nunca, tenerlo corriendo es
//! riesgo sin beneficio. NetFix lo muestra de un vistazo:
//! - Windows: `sc query Spooler` — el código numérico de estado es
//!   locale-independiente (4 = RUNNING en cualquier idioma).
//! - macOS: `launchctl list org.cups.cupsd` (PID presente = corriendo).
//! - Linux: `systemctl is-active cups` (exit code; sin systemd → error
//!   informativo, no inventado).
//!
//! Estados: "risk" (corriendo), "ok" (detenido), "unknown" (sin datos).

use serde::Serialize;

use crate::i18n::tr;
use crate::net_ops::{read_output_file, run_capture_silent, temp_path, RunningOs};

#[derive(Serialize)]
pub struct SpoolerStatus {
    pub running: bool,
    pub status: String, // "risk" | "ok" | "unknown"
    pub detail: String,
}

pub fn parse_sc_query_state(content: &str) -> Option<u32> {
    for line in content.lines() {
        let lower = line.to_lowercase();
        if lower.contains("state") || lower.contains("estado") {
            if let Some(idx) = line.find(':') {
                let after = line[idx + 1..].trim();
                let num: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = num.parse::<u32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// launchctl list: con PID corriendo; sin PID y exit ok = cargado pero
/// detenido; sin la etiqueta = no cargado.
pub fn parse_launchctl_cups(content: &str, succeeded: bool) -> &'static str {
    if !succeeded {
        return "ok"; // servicio no cargado: nada escuchando.
    }
    if content.contains("\"PID\"") {
        "risk"
    } else {
        "ok"
    }
}

#[tauri::command]
pub fn spooler_status() -> Result<SpoolerStatus, String> {
    match RunningOs::detect() {
        RunningOs::Windows => windows_spooler(),
        RunningOs::Macos => macos_spooler(),
        RunningOs::Linux => linux_spooler(),
        _ => Err(tr(
            "Estado del spooler no disponible en este sistema.",
            "Spooler status is not available on this OS.",
        )
        .to_string()),
    }
}

fn windows_spooler() -> Result<SpoolerStatus, String> {
    let out = temp_path("netfix_spooler", "log");
    let code = run_capture_silent(&["sc", "query", "Spooler"], &out);
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Err(tr(
            "No se pudo consultar el servicio Spooler.",
            "Could not query the Spooler service.",
        )
        .to_string());
    }
    // 4=RUNNING, 1=STOPPED (codigos SERVICE_* independientes del idioma).
    match parse_sc_query_state(&content) {
        Some(4) => Ok(SpoolerStatus {
            running: true,
            status: "risk".into(),
            detail: "Spooler RUNNING".into(),
        }),
        Some(1) => Ok(SpoolerStatus {
            running: false,
            status: "ok".into(),
            detail: "Spooler STOPPED".into(),
        }),
        Some(n) => Ok(SpoolerStatus {
            running: false,
            status: "unknown".into(),
            detail: format!("Spooler estado {n}"),
        }),
        None => Ok(SpoolerStatus {
            running: false,
            status: "unknown".into(),
            detail: String::new(),
        }),
    }
}

fn macos_spooler() -> Result<SpoolerStatus, String> {
    let out = temp_path("netfix_cups", "log");
    let code = run_capture_silent(&["launchctl", "list", "org.cups.cupsd"], &out);
    let content = read_output_file(&out);
    if code.is_err() && content.trim().is_empty() {
        return Ok(SpoolerStatus {
            running: false,
            status: "ok".into(),
            detail: "CUPS no cargado".into(),
        });
    }
    let status = parse_launchctl_cups(&content, code.is_ok());
    Ok(SpoolerStatus {
        running: status == "risk",
        status: status.into(),
        detail: if status == "risk" { "CUPS corriendo".into() } else { "CUPS detenido".into() },
    })
}

fn linux_spooler() -> Result<SpoolerStatus, String> {
    let out = temp_path("netfix_cups", "log");
    let code = run_capture_silent(&["systemctl", "is-active", "cups"], &out);
    let _content = read_output_file(&out);
    Ok(match code {
        Ok(0) => SpoolerStatus { running: true, status: "risk".into(), detail: "CUPS active".into() },
        Ok(_) => SpoolerStatus { running: false, status: "ok".into(), detail: "CUPS inactivo".into() },
        Err(_) => SpoolerStatus { running: false, status: "unknown".into(), detail: String::new() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sc_query_ingles_y_espanol() {
        let en = "        STATE              : 4  RUNNING\n";
        assert_eq!(parse_sc_query_state(en), Some(4));
        let es = "        ESTADO             : 1  DETENIDO\n";
        assert_eq!(parse_sc_query_state(es), Some(1));
        assert_eq!(parse_sc_query_state("sin estado aqui"), None);
        assert_eq!(parse_sc_query_state(""), None);
    }

    #[test]
    fn parse_launchctl_cups_running_y_detendido() {
        let running = "{\n\t\"PID\" = 4242;\n};\n";
        assert_eq!(parse_launchctl_cups(running, true), "risk");
        assert_eq!(parse_launchctl_cups("LimitLoadToSessionType = System", true), "ok");
        assert_eq!(parse_launchctl_cups("", false), "ok");
    }
}
