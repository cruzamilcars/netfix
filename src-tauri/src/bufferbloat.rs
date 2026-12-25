//! Bufferbloat: latencia bajo carga sostenida.
//!
//! "¿Se corta la videollamada cuando alguien descarga?" es la pregunta que
//! el test de velocidad no responde. Si las colas del router/ONT no están
//! controladas (bufferbloat), la latencia en reposo es normal pero con la
//! descarga al 100% se dispara y todo lo interactivo sufre. El estandar
//! 2025-2026 (Waveform, Ookla, Cloudflare) mide latencia en reposo frente a
//! latencia con carga y otorga un grado A-D por el incremento.
//!
//! Aquí la carga es una descarga real a Cloudflare (sin clave) corriendo en
//! un hilo, mientras el ping corre en el hilo principal sobre el mismo host:
//! mismo camino, sin dependencias nuevas. Las bandas de grado se inspiran en
//! Waveform (<30 / <100 / <300 ms).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::AppHandle;

use crate::diag::{parse_ping, validate_host};
use crate::i18n::tr;
use crate::net_ops::{
    RunningOs, log, read_output_file, run_capture_silent, spawn_capture, temp_path,
    wait_with_timeout,
};
use crate::speedtest::{bytes_to_mbps, curl_devnull, parse_speed_download, DEFAULT_SPEED_URL};

/// Host de ping: el mismo destino de la carga, para medir el camino real.
const PING_HOST: &str = "speed.cloudflare.com";
/// Muestras por ronda de ping (5 ≈ 4 s), igual que el monitor de ping.
const PING_COUNT: &str = "5";
/// Pausa tras arrancar la carga: que las colas se saturen antes de medir.
const WARMUP: Duration = Duration::from_millis(1500);
/// Tope por ronda de descarga (curl -m); el bucle corta con `stop`.
const LOAD_TIMEOUT_SECS: u64 = 45;

#[derive(Serialize)]
pub struct BufferbloatResult {
    pub host: String,
    /// Latencia media en reposo (ms). None = no medible.
    pub baseline_avg_ms: Option<f64>,
    /// Latencia media con la descarga al 100% (ms). None = sin respuesta.
    pub loaded_avg_ms: Option<f64>,
    /// Incremento en ms, clamped a 0 (ruido puede hacerlo bajar). None sin ambas.
    pub increase_ms: Option<f64>,
    /// Incremento en % sobre el reposo. None si el reposo es 0 o falta el incremento.
    pub increase_pct: Option<f64>,
    /// "A" | "B" | "C" | "D" | "unknown".
    pub grade: String,
    /// Throughput medio real de la carga aplicada durante el test (Mbps).
    pub load_mbps: Option<f64>,
}

/// Grado por incremento de latencia (bandas inspiradas en Waveform):
/// <30 ms = A, <100 = B, <300 = C, >=300 = D. Sin incremento = unknown.
pub fn grade_for(increase_ms: Option<f64>) -> &'static str {
    match increase_ms {
        None => "unknown",
        Some(v) if v < 30.0 => "A",
        Some(v) if v < 100.0 => "B",
        Some(v) if v < 300.0 => "C",
        Some(_) => "D",
    }
}

/// Incremento = max(carga - reposo, 0): el ruido puede hacer que baje y un
/// incremento negativo no es bufferbloat. Falta cualquiera de los dos -> None
/// (no se inventa el número).
pub fn increase_ms(baseline_ms: Option<f64>, loaded_ms: Option<f64>) -> Option<f64> {
    let (b, l) = (baseline_ms?, loaded_ms?);
    Some(((l - b).max(0.0) * 10.0).round() / 10.0)
}

/// Porcentaje de incremento sobre el reposo. Reposo 0 -> None (sin dividir
/// por cero: 0 ms de reposo no explica porcentajes honestos).
pub fn increase_pct(baseline_ms: Option<f64>, increase: Option<f64>) -> Option<f64> {
    let b = baseline_ms?;
    let inc = increase?;
    if b <= 0.0 {
        return None;
    }
    Some((inc * 100.0 / b * 10.0).round() / 10.0)
}

/// Veredicto final. Sin reposo medible no hay test (unknown). Con reposo pero
/// sin respuesta bajo carga, peor caso: sin eco = colas saturadas o pérdida
/// total -> D (sin inventar el incremento: sigue siendo None). Con ambas
/// medias, grado por el incremento.
pub fn verdict(baseline_ms: Option<f64>, loaded_ms: Option<f64>) -> &'static str {
    let Some(b) = baseline_ms else {
        return "unknown";
    };
    let Some(l) = loaded_ms else {
        return "D";
    };
    grade_for(increase_ms(Some(b), Some(l)))
}

/// Una ronda de ping (5 muestras) -> media en ms. Cualquier fallo -> None.
fn ping_round(host: &str) -> Option<f64> {
    let out = temp_path("netfix_bb_ping", "log");
    let code = match RunningOs::detect() {
        RunningOs::Windows => run_capture_silent(&["ping", "-n", PING_COUNT, host], &out),
        RunningOs::Macos | RunningOs::Linux => run_capture_silent(&["ping", "-c", PING_COUNT, host], &out),
        RunningOs::Other => return None,
    };
    let output = read_output_file(&out);
    if code.is_err() {
        return None;
    }
    parse_ping(&output).1
}

/// Descarga en bucle hasta que `stop` esté en true: es la carga sostenida
/// sobre la que se mide la latencia. Devuelve el throughput medio real
/// (Mbps) de lo descargado; si ninguna ronda completa, None (sin carga que
/// reportar, no un 0 inventado).
fn run_load(stop: Arc<AtomicBool>) -> Option<f64> {
    let mut total_bytes = 0.0f64;
    let mut total_secs = 0.0f64;
    while !stop.load(Ordering::Relaxed) {
        let out = temp_path("netfix_bb_load", "log");
        let started = Instant::now();
        let parts = vec![
            "curl".to_string(),
            "-L".to_string(),
            "-s".to_string(),
            "-m".to_string(),
            LOAD_TIMEOUT_SECS.to_string(),
            "-o".to_string(),
            curl_devnull().to_string(),
            "-w".to_string(),
            "%{speed_download}".to_string(),
            DEFAULT_SPEED_URL.to_string(),
        ];
        let mut child = match spawn_capture(&parts, &out) {
            Ok(c) => c,
            Err(_) => break,
        };
        let status = wait_with_timeout(&mut child, LOAD_TIMEOUT_SECS + 5);
        let elapsed = started.elapsed().as_secs_f64();
        let content = read_output_file(&out);
        // Sin red o sin curl: no hay carga que mantener ni que reportar.
        if status != Some(0) {
            break;
        }
        if let Some(bps) = parse_speed_download(&content) {
            total_bytes += bps * elapsed;
            total_secs += elapsed;
        }
    }
    if total_secs <= 0.0 || total_bytes <= 0.0 {
        None
    } else {
        Some(bytes_to_mbps(total_bytes / total_secs))
    }
}

#[tauri::command]
pub fn bufferbloat_test(app: AppHandle) -> Result<BufferbloatResult, String> {
    let host = validate_host(PING_HOST)?;
    log(
        &app,
        "info",
        tr(
            "Midiendo bufferbloat: latencia en reposo...",
            "Measuring bufferbloat: idle latency...",
        ),
    );

    // 1) Reposo: latencia base sin carga.
    let baseline = ping_round(&host);
    if baseline.is_none() {
        return Err(tr(
            "No se pudo medir la latencia en reposo (ping bloqueado o sin red).",
            "Could not measure idle latency (ping blocked or no network).",
        )
        .to_string());
    }

    // 2) Carga sostenida en un hilo mientras el ping corre en el principal.
    let stop = Arc::new(AtomicBool::new(false));
    let stop_loader = Arc::clone(&stop);
    let loader = thread::spawn(move || run_load(stop_loader));

    // 3) Warmup: que las colas se saturen antes de medir.
    thread::sleep(WARMUP);

    // 4) Latencia bajo carga, mismo host y mismo camino que el reposo.
    let loaded = ping_round(&host);

    // 5) Cortar la carga y recoger el throughput real aplicado.
    stop.store(true, Ordering::Relaxed);
    let load_mbps = loader.join().unwrap_or(None);

    let increase = increase_ms(baseline, loaded);
    let pct = increase_pct(baseline, increase);
    let grade = verdict(baseline, loaded);

    log(
        &app,
        "success",
        format!(
            "{}: {} ms -> {} ms (+{} ms) [{}]",
            tr("Bufferbloat", "Bufferbloat"),
            baseline.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            loaded.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            increase.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            grade
        ),
    );
    if let Some(mbps) = load_mbps {
        log(
            &app,
            "info",
            format!(
                "{}: {mbps} Mbps",
                tr("Carga aplicada", "Applied load")
            ),
        );
    }

    Ok(BufferbloatResult {
        host,
        baseline_avg_ms: baseline,
        loaded_avg_ms: loaded,
        increase_ms: increase,
        increase_pct: pct,
        grade: grade.to_string(),
        load_mbps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grade_bandas_waveform() {
        assert_eq!(grade_for(None), "unknown");
        assert_eq!(grade_for(Some(0.0)), "A");
        assert_eq!(grade_for(Some(29.9)), "A");
        assert_eq!(grade_for(Some(30.0)), "B");
        assert_eq!(grade_for(Some(99.9)), "B");
        assert_eq!(grade_for(Some(100.0)), "C");
        assert_eq!(grade_for(Some(299.9)), "C");
        assert_eq!(grade_for(Some(300.0)), "D");
        assert_eq!(grade_for(Some(5000.0)), "D");
    }

    #[test]
    fn increase_clampa_a_cero_y_redondea() {
        // Carga por debajo del reposo: ruido, no bufferbloat -> 0.
        assert_eq!(increase_ms(Some(50.0), Some(40.0)), Some(0.0));
        assert_eq!(increase_ms(Some(20.0), Some(45.4)), Some(25.4));
        assert_eq!(increase_ms(Some(20.0), Some(45.46)), Some(25.5));
        // Falta cualquiera de las dos medias -> None (sin número inventado).
        assert_eq!(increase_ms(None, Some(40.0)), None);
        assert_eq!(increase_ms(Some(20.0), None), None);
        assert_eq!(increase_ms(None, None), None);
    }

    #[test]
    fn pct_sobre_reposo_y_sin_division_por_cero() {
        assert_eq!(increase_pct(Some(20.0), Some(40.0)), Some(200.0));
        assert_eq!(increase_pct(Some(33.0), Some(10.0)), Some(30.3));
        assert_eq!(increase_pct(Some(0.0), Some(10.0)), None);
        assert_eq!(increase_pct(None, Some(10.0)), None);
        assert_eq!(increase_pct(Some(20.0), None), None);
    }

    #[test]
    fn verdict_sin_reposo_unknown_sin_respuesta_d() {
        // Sin latencia base no hay test.
        assert_eq!(verdict(None, None), "unknown");
        assert_eq!(verdict(None, Some(80.0)), "unknown");
        // Reposo bien pero sin eco bajo carga: peor caso (colas saturadas).
        assert_eq!(verdict(Some(15.0), None), "D");
        // Con ambas medias manda el incremento.
        assert_eq!(verdict(Some(15.0), Some(20.0)), "A");
        assert_eq!(verdict(Some(15.0), Some(80.0)), "B");
        assert_eq!(verdict(Some(15.0), Some(120.0)), "C");
        assert_eq!(verdict(Some(15.0), Some(400.0)), "D");
    }
}
