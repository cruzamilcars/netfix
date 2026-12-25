//! Test de velocidad completo: descarga, subida, latencia y jitter.
//!
//! "¿Va lenta mi conexión o es el sitio?" se responde midiendo throughput
//! real contra un endpoint conocido (Cloudflare speed, sin clave). curl
//! reporta `speed_download`/`speed_upload` (bytes/s) como numeros puros
//! locale-independientes, y `time_starttransfer` para latencia. El
//! estandar 2025-2026 de cualquier test (Ookla, fast.com, Cloudflare)
//! reporta descarga + subida + latencia + jitter; la descarga sola ya no
//! alcanza. La URL es fija por defecto; una URL propia solo se acepta si
//! es http(s) sin espacios ni metacaracteres de shell (viaja como
//! argumento separado, nunca interpolada). Con URL propia solo se mide
//! descarga: no conocemos su endpoint de subida ni uno de latencia
//! representativo (None honesto, no cero inventado).

use serde::Serialize;

use tauri::AppHandle;

use crate::i18n::tr;
use crate::net_ops::{log, read_output_file, run_capture_silent, temp_path};

pub const DEFAULT_SPEED_URL: &str = "https://speed.cloudflare.com/__down?bytes=10000000";
/// Endpoint de subida de Cloudflare (acepta POST binario, verificado en vivo).
const UPLOAD_URL: &str = "https://speed.cloudflare.com/__up";
/// Latencia contra un cuerpo de 0 bytes: solo el viaje, no la transferencia.
const LATENCY_URL: &str = "https://speed.cloudflare.com/__down?bytes=0";
/// Payload de subida: suficiente para un throughput estable, pequeno para
/// no tardar ni ocupar disco (se borra tras la medicion).
const UPLOAD_BYTES: usize = 5 * 1024 * 1024;
/// Muestras de latencia para promedio + jitter (5: lo que usan fast.com
/// y la guia de Cloudflare - suficiente para variacion real).
const LATENCY_SAMPLES: usize = 5;

#[derive(Serialize)]
pub struct SpeedResult {
    /// Megabits por segundo (bytes/s * 8 / 1e6), redondeado a 1 decimal.
    pub mbps: f64,
    /// Bytes/s crudos reportados por curl.
    pub bytes_per_sec: f64,
    pub target: String,
    /// Subida en Mbps (None si fallo o la URL no es el endpoint default).
    pub upload_mbps: Option<f64>,
    /// Latencia promedio en ms (None con URL propia, ver modulos).
    pub latency_ms: Option<f64>,
    /// Jitter en ms: media de las variaciones absolutas entre muestras
    /// consecutivas (semejante al RFC 3550). None con <2 muestras.
    pub jitter_ms: Option<f64>,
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

/// Convierte `%{time_starttransfer}` (segundos float, locale-independiente)
/// a milisegundos con 1 decimal. Basura/vacio -> None.
pub fn seconds_to_ms(output: &str) -> Option<f64> {
    parse_speed_download(output).map(|s| (s * 1000.0 * 10.0).round() / 10.0)
}

/// Jitter: media de las variaciones absolutas entre muestras
/// consecutivas (semejante al calculo de jitter del RFC 3550). Menos de
/// 2 muestras -> None (no se inventa estabilidad).
pub fn jitter_ms(samples: &[f64]) -> Option<f64> {
    if samples.len() < 2 {
        return None;
    }
    let mut sum = 0.0;
    for pair in samples.windows(2) {
        sum += (pair[1] - pair[0]).abs();
    }
    Some((sum / (samples.len() - 1) as f64 * 10.0).round() / 10.0)
}

/// Promedio de muestras en ms con 1 decimal. Vacio -> None.
pub fn avg_ms(samples: &[f64]) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let sum: f64 = samples.iter().sum();
    Some((sum / samples.len() as f64 * 10.0).round() / 10.0)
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

/// Dispositivo de descarte de curl: la transferencia va a NUL/devnull y
/// solo el write-out (numero) queda en el archivo de salida.
pub(crate) fn curl_devnull() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

/// Una muestra de latencia: `time_starttransfer` (ida y vuelta hasta el
/// primer byte) de una request minima. Fallo de red -> None.
fn latency_sample(url: &str) -> Option<f64> {
    let out = temp_path("netfix_lat", "log");
    let code = run_capture_silent(
        &["curl", "-s", "-m", "10", "-o", curl_devnull(), "-w", "%{time_starttransfer}", url],
        &out,
    );
    let content = read_output_file(&out);
    if code.ok() != Some(0) {
        return None;
    }
    seconds_to_ms(&content)
}

/// Subida contra UPLOAD_URL con payload temporal de UPLOAD_BYTES (patron
/// no trivial, no comprimible). El payload se borra siempre; un fallo
/// devuelve None sin romper la medicion de descarga.
fn measure_upload() -> Option<f64> {
    let payload = temp_path("netfix_up_payload", "bin");
    let mut data = vec![0u8; UPLOAD_BYTES];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = (i % 251) as u8;
    }
    std::fs::write(&payload, &data).ok()?;
    let out = temp_path("netfix_upload", "log");
    let data_arg = format!("@{}", payload.display());
    let code = run_capture_silent(
        &[
            "curl",
            "-s",
            "-m",
            "60",
            "-X",
            "POST",
            "--data-binary",
            &data_arg,
            "-o",
            curl_devnull(),
            "-w",
            "%{speed_upload}",
            UPLOAD_URL,
        ],
        &out,
    );
    let _ = std::fs::remove_file(&payload);
    let content = read_output_file(&out);
    if code.ok() != Some(0) {
        return None;
    }
    parse_speed_download(&content).map(bytes_to_mbps)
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
    // Solo el endpoint default expone subida y un camino de latencia
    // representativo; con URL propia se mide descarga y nada mas
    // (None honesto en los demas campos).
    let default_endpoint = target == DEFAULT_SPEED_URL;

    // Latencia + jitter ANTES de la descarga: no dejan que el trafico
    // grosso contamine las muestras, y son baratas (5 requests de 0
    // bytes) - si la red esta caida, ni siquiera llegamos a la descarga.
    let (latency_ms, jitter_ms) = if default_endpoint {
        let samples: Vec<f64> = (0..LATENCY_SAMPLES)
            .filter_map(|_| latency_sample(LATENCY_URL))
            .collect();
        (avg_ms(&samples), jitter_ms(&samples))
    } else {
        (None, None)
    };

    let out = temp_path("netfix_speed", "log");
    let code = run_capture_silent(
        &[
            "curl",
            "-L",
            "-s",
            "-m",
            "30",
            "-o",
            curl_devnull(),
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

    // Subida al final: es la medicion mas larga (~5 MB) y la mas
    // propensa a fallar - jamas debe tirarse abajo la descarga ya
    // medida.
    let upload_mbps = if default_endpoint { measure_upload() } else { None };
    if let Some(up) = upload_mbps {
        log(&app, "success", format!("{}: {up} Mbps", tr("Subida", "Upload")));
    }
    if let Some(lat) = latency_ms {
        let jitter_txt = jitter_ms
            .map(|j| format!(" | {} {j} ms", tr("jitter", "jitter")))
            .unwrap_or_default();
        log(&app, "info", format!("{}: {lat} ms{jitter_txt}", tr("Latencia", "Latency")));
    }

    Ok(SpeedResult { mbps, bytes_per_sec: bps, target, upload_mbps, latency_ms, jitter_ms })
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

    #[test]
    fn seconds_to_ms_convierte_y_rechaza_basura() {
        assert_eq!(seconds_to_ms("0.178541"), Some(178.5));
        assert_eq!(seconds_to_ms("  0.5\n"), Some(500.0));
        assert_eq!(seconds_to_ms("0"), Some(0.0));
        assert_eq!(seconds_to_ms(""), None);
        assert_eq!(seconds_to_ms("time_total=1.2"), None);
        assert_eq!(seconds_to_ms("NaN"), None);
    }

    #[test]
    fn jitter_media_de_variaciones_absolutas() {
        // |110-100| + |105-110| = 15 / 2 = 7.5
        assert_eq!(jitter_ms(&[100.0, 110.0, 105.0]), Some(7.5));
        // Red estable: variacion cero.
        assert_eq!(jitter_ms(&[50.0, 50.0]), Some(0.0));
        // Sin muestra previa no hay variacion que reportar.
        assert_eq!(jitter_ms(&[50.0]), None);
        assert_eq!(jitter_ms(&[]), None);
    }

    #[test]
    fn avg_ms_promedia_y_redondea() {
        assert_eq!(avg_ms(&[100.0, 150.0]), Some(125.0));
        assert_eq!(avg_ms(&[10.0, 11.0, 12.0]), Some(11.0));
        assert_eq!(avg_ms(&[]), None);
    }
}
