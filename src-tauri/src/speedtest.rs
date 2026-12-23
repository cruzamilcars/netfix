//! Test de velocidad de descarga (curl write-out).
//!
//! "¿Va lenta mi conexión o es el sitio?" se responde midiendo throughput
//! real contra un endpoint de descarga conocido (Cloudflare speed,
//! sin clave). curl reporta `speed_download` (bytes/s) como numero puro
//! locale-independiente. La URL es fija por defecto; una URL propia solo
//! se acepta si es http(s) sin espacios ni metacaracteres de shell (viaja
//! como argumento separado, nunca interpolada).

use serde::Serialize;

use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, read_output_file, run_capture_silent, temp_path};

pub const DEFAULT_SPEED_URL: &str = "https://speed.cloudflare.com/__down?bytes=10000000";

#[derive(Serialize)]
pub struct SpeedResult {
    /// Megabits por segundo (bytes/s * 8 / 1e6), redondeado a 1 decimal.
    pub mbps: f64,
    /// Bytes/s crudos reportados por curl.
    pub bytes_per_sec: f64,
    pub target: String,
}

/// Parsea la salida numerica de `curl -w %{speed_download}`: primer token
/// float no negativo finito. Basura/vacio -> None (nunca 0 inventado).
pub fn parse_speed_download(output: &str) -> Option<f64> {
    for token in output.split_whitespace() {
        if let Ok(v) = token.trim().parse::<f64>() {
            if v.is_finite() && v >= 0.0 {
                return Some(v);
            }
        }
    }
    None
}

pub fn bytes_to_mbps(bytes_per_sec: f64) -> f64 {
    ((bytes_per_sec * 8.0) / 1_000_000.0 * 10.0).round() / 10.0
}

/// URL utilizable como argumento curl: http(s), sin espacios ni comillas
/// ni saltos de linea. Vacia -> default Cloudflare.
pub fn valid_speed_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty() {
        return Some(DEFAULT_SPEED_URL.to_string());
    }
    if url.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '`') {
        return None;
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        Some(url.to_string())
    } else {
        None
    }
}

#[tauri::command]
pub fn speed_test(app: AppHandle, url: Option<String>) -> Result<SpeedResult, String> {
    let target = valid_speed_url(url.as_deref().unwrap_or("")).ok_or_else(|| {
        tr(
            "URL invalida: usa http(s):// sin espacios.",
            "Invalid URL: use http(s):// without spaces.",
        )
        .to_string()
    })?;
    let out = temp_path("netfix_speed", "log");
    // curl escribe el numero a stdout; la descarga va a NUL/devnull.
    let devnull: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let code = run_capture_silent(
        &[
            "curl",
            "-L",
            "-s",
            "-m",
            "30",
            "-o",
            devnull,
            "-w",
            "%{speed_download}",
            &target,
        ],
        &out,
    );
    let content = read_output_file(&out);
    if code.is_err() {
        return Err(tr(
            "No se pudo medir la velocidad (sin conexion o curl no disponible).",
            "Could not measure speed (no connection or curl unavailable).",
        )
        .to_string());
    }
    let bps = parse_speed_download(&content).ok_or_else(|| {
        tr(
            "curl no devolvio una velocidad valida.",
            "curl did not return a valid speed.",
        )
        .to_string()
    })?;
    let mbps = bytes_to_mbps(bps);
    log(
        &app,
        "success",
        format!("{}: {mbps} Mbps ({target})", tr("Descarga", "Download")),
    );
    Ok(SpeedResult { mbps, bytes_per_sec: bps, target })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_speed_download_ok_y_basura() {
        assert_eq!(parse_speed_download("12500000"), Some(12_500_000.0));
        assert_eq!(parse_speed_download("  8123456.7\n"), Some(8123456.7));
        // curl puede anteponer warnings? el primer token numerico manda.
        assert_eq!(parse_speed_download("0"), Some(0.0));
        assert_eq!(parse_speed_download(""), None);
        assert_eq!(parse_speed_download("error de red"), None);
        assert_eq!(parse_speed_download("-5"), None);
        assert_eq!(parse_speed_download("NaN"), None);
    }

    #[test]
    fn bytes_to_mbps_conversion() {
        assert_eq!(bytes_to_mbps(12_500_000.0), 100.0);
        assert_eq!(bytes_to_mbps(1_250_000.0), 10.0);
        assert_eq!(bytes_to_mbps(0.0), 0.0);
    }

    #[test]
    fn valid_speed_url_reglas() {
        assert_eq!(valid_speed_url("").as_deref(), Some(DEFAULT_SPEED_URL));
        assert_eq!(
            valid_speed_url("https://example.com/file.bin").as_deref(),
            Some("https://example.com/file.bin")
        );
        for bad in [
            "ftp://x/y",
            "example.com",
            "https://exa mple.com",
            "https://x\"; rm -rf",
            "javascript:alert(1)",
        ] {
            assert!(valid_speed_url(bad).is_none(), "paso: {bad}");
        }
    }
}
