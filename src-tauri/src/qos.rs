//! QoS / Prioridad de tráfico por aplicación.
//!
//! - Windows: política DSCP 46 (EF) por ejecutable vía cmdlet nativo
//!   New-NetQosPolicy / Remove-NetQosPolicy (requiere admin).
//! - Linux: qdisc HTB + cgroup v1 (net_cls) — experimental; la velocidad se
//!   detecta de /sys/class/net/<iface>/speed. En cgroup v2 no hay clasificación
//!   por proceso estándar y se informa al usuario.
//! - macOS: sin soporte nativo por app (se devuelve un error informativo).

use std::fs;
use std::path::PathBuf;

use tauri::AppHandle;

use crate::net_ops::{
    finish_capture, log, read_output_file, spawn_capture, temp_path, RunningOs,
};

#[derive(serde::Serialize)]
pub struct QosResult {
    pub os: String,
    pub message: String,
    pub needs_restart: bool,
}

/// Valida el nombre de proceso: solo letras, dígitos, punto, guion bajo y guion.
/// Evita inyección de caracteres en los scripts generados.
fn validate_proc_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Indica el nombre del ejecutable (p. ej. chrome, spotify, game).".into());
    }
    if trimmed.len() > 64 || !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
        return Err(format!(
            "Nombre de proceso inválido: «{trimmed}». Usa solo letras, números, punto, guion o guion bajo."
        ));
    }
    Ok(trimmed.to_string())
}

fn write_ps1(content: &str) -> Result<PathBuf, String> {
    let ps = temp_path("netfix_qos", "ps1");
    let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
    for unit in content.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    fs::write(&ps, bytes).map_err(|e| e.to_string())?;
    Ok(ps)
}

fn ps_base() -> Vec<String> {
    vec![
        String::from("powershell"),
        String::from("-NoProfile"),
        String::from("-NonInteractive"),
        String::from("-ExecutionPolicy"),
        String::from("Bypass"),
        String::from("-File"),
    ]
}

// ────────────────────────────── Windows ────

/// Crea la política con el cmdlet nativo (Windows 8+/Server 2012+).
/// No toca el registro ni requiere gpupdate.
fn windows_apply_script(proc_name: &str) -> String {
    format!(
        r#"
$ErrorActionPreference = 'Stop'
$name = 'NetFix-{proc_name}'
$existing = Get-NetQosPolicy -Name $name -ErrorAction SilentlyContinue
if ($existing) {{
    Remove-NetQosPolicy -Name $name -Confirm:$false -ErrorAction SilentlyContinue | Out-Null
}}
New-NetQosPolicy -Name $name -AppPathName '{proc_name}.exe' -DSCPAction 46 -IPProtocol Both -NetworkProfile All | Out-Null
Write-Output ('ok: ' + $name)
"#,
        proc_name = proc_name.replace(['"', '\''], "")
    )
}

fn windows_clear_script(proc_name: &str) -> String {
    format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$name = 'NetFix-{proc_name}'
$legacyRegistry = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS'
if (Test-Path "$legacyRegistry\$name") {{
    # Limpia políticas creadas por versiones anteriores de NetFix (vía registro)
    Remove-Item -Path "$legacyRegistry\$name" -Recurse -Force -ErrorAction SilentlyContinue
}}
Remove-NetQosPolicy -Name $name -Confirm:$false -ErrorAction SilentlyContinue | Out-Null
Write-Output ('ok removed: ' + $name)
"#,
        proc_name = proc_name.replace(['"', '\''], "")
    )
}

// ────────────────────────────── Linux ────

fn linux_apply_script(proc_name: &str) -> String {
    format!(
        r#"#!/bin/sh
set -e
IFACE=$({{ ip route show default | awk '{{print $5; exit}}' || echo eth0; }})
if [ -z "$IFACE" ]; then
  echo "error: no se detectó interfaz de red por defecto" >&2
  exit 1
fi
# Detecta la velocidad real del enlace (Mbps); respaldo 100 Mbps
SPEED=$(cat "/sys/class/net/$IFACE/speed" 2>/dev/null || echo 100)
case "$SPEED" in
  ''|*[!0-9]*) SPEED=100 ;;
esac
if [ "$SPEED" -lt 1 ] || [ "$SPEED" -gt 1000000 ]; then SPEED=100; fi
HIGH=$SPEED
LOW=$((SPEED / 10))
[ "$LOW" -lt 1 ] && LOW=1
echo "info: interfaz $IFACE a ${{SPEED}} Mbps (alta ${{HIGH}} / baja ${{LOW}})"
# Limpia configuración previa si existe
tc qdisc del dev "$IFACE" root 2>/dev/null || true
tc qdisc add dev "$IFACE" root handle 1: htb default 30
tc class add dev "$IFACE" parent 1: classid 1:10 htb rate "${{HIGH}}mbit" ceil "${{HIGH}}mbit" prio 0
tc class add dev "$IFACE" parent 1: classid 1:30 htb rate "${{LOW}}mbit" ceil "${{LOW}}mbit" prio 7
# Filtro por marca de cgroup
if [ -d /sys/fs/cgroup/net_cls ]; then
  # cgroup v1: los procesos de la app entran en el cgroup marcado (clase alta)
  CG=/sys/fs/cgroup/net_cls/netfix
  mkdir -p "$CG"
  echo 0x00000010 > "$CG"/net_cls.classid
  PID=$(pgrep -x '{proc_name}' | head -n1)
  if [ -n "$PID" ]; then
    echo "$PID" > "$CG"/tasks
    echo "ok: proceso {proc_name} (PID $PID) añadido al cgroup prioritario"
  else
    echo "aviso: {proc_name} no se está ejecutando; añade sus PIDs más tarde a /sys/fs/cgroup/net_cls/netfix/tasks" >&2
  fi
  tc filter add dev "$IFACE" parent 1: protocol ip prio 10 handle 1: cgroup
  echo "ok: cgroup v1"
else
  # cgroup v2: sin net_cls no se puede clasificar por proceso con tc/cgroup
  # estándar; dejamos solo el qdisc HTB base e informamos al usuario.
  echo "aviso: cgroup v2 detectado — la clasificación por proceso no está soportada; se aplica solo el qdisc base" >&2
fi
echo "ok: QoS aplicado en $IFACE para {proc_name}"
"#,
        proc_name = proc_name.replace(['"', '\'', ';'], "")
    )
}

fn linux_clear_script() -> String {
    r#"#!/bin/sh
IFACE=$(ip route show default | awk '{print $5; exit}')
if [ -n "$IFACE" ]; then
  tc qdisc del dev "$IFACE" root 2>/dev/null || true
fi
if [ -d /sys/fs/cgroup/net_cls/netfix ]; then
  rmdir /sys/fs/cgroup/net_cls/netfix 2>/dev/null || true
fi
echo "ok: QoS eliminado"
"#
    .to_string()
}

// ────────────────────────────── Comandos ────

#[tauri::command]
pub fn apply_priority(app: AppHandle, process_name: String) -> Result<QosResult, String> {
    let proc_name = validate_proc_name(&process_name)?;
    let os = RunningOs::detect();

    match os {
        RunningOs::Windows => {
            log(&app, "info", "Se necesita permiso de administrador para la política QoS (DSCP 46).");
            let script = windows_apply_script(&proc_name);
            let ps = write_ps1(&script)?;
            let mut full: Vec<String> = ps_base();
            full.push(ps.display().to_string());
            let out = temp_path("netfix_qos_out", "log");
            let child = spawn_capture(&full, &out).map_err(|e| {
                let _ = fs::remove_file(&ps);
                e
            })?;
            let code = finish_capture(child).map_err(|e| {
                let _ = fs::remove_file(&ps);
                e
            })?;
            let _ = fs::remove_file(&ps);
            let output = read_output_file(&out);
            if !output.trim().is_empty() {
                log(&app, "out", output.trim().to_string());
            }
            if code != 0 {
                return Err(format!(
                    "La política QoS no se pudo aplicar (código {code}). ¿Rechazaste el aviso de administrador?"
                ));
            }
            log(&app, "success", format!("Política DSCP 46 aplicada a {proc_name}.exe."));
            Ok(QosResult {
                os: "Windows".into(),
                message: "Prioridad aplicada: el tráfico de este programa se marcará como DSCP 46 (voice/video).\n\
                          Nota: requiere reiniciar la aplicación (y que el router/hotspot respete DSCP) para surtir efecto pleno."
                    .into(),
                needs_restart: true,
            })
        }
        RunningOs::Linux => {
            log(&app, "info", "Se necesita pkexec para configurar el qdisc tc.");
            let script = linux_apply_script(&proc_name);
            let sh = temp_path("netfix_qos_linux", "sh");
            fs::write(&sh, script).map_err(|e| e.to_string())?;
            let out = temp_path("netfix_qos_out", "log");
            let child = spawn_capture(
                &["pkexec", "sh", sh.display().to_string().as_str()].map(|s| s.to_string()),
                &out,
            )
            .map_err(|e| e.to_string())?;
            let code = finish_capture(child)?;
            let output = read_output_file(&out);
            for line in output.lines() {
                let t = line.trim_end();
                if !t.is_empty() {
                    log(&app, "out", t);
                }
            }
            if code != 0 {
                return Err(format!(
                    "pkexec falló (código {code}). ¿Rechazaste el diálogo de administrador?"
                ));
            }
            Ok(QosResult {
                os: "Linux".into(),
                message: "QoS aplicado con HTB (clase alta 1:10 / baja 1:30), ajustado a la velocidad real del enlace.\n\
                          Experimental: en cgroup v1 clasifica por proceso (net_cls); en cgroup v2 (Ubuntu 22.04+/Fedora por defecto) solo se aplica el qdisc base sin clasificación por proceso. Verifica con 'tc -s qdisc show'."
                    .into(),
                needs_restart: false,
            })
        }
        RunningOs::Macos => Err(
            "macOS no permite priorizar tráfico por aplicación de forma nativa sin herramientas de terceros.\n\
             Alternativa: usa una policy service (pf) para marcar DSCP a nivel de red, o prioriza en el router."
                .into(),
        ),
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

#[tauri::command]
pub fn clear_priority(app: AppHandle, process_name: String) -> Result<QosResult, String> {
    let proc_name = validate_proc_name(&process_name)?;
    let os = RunningOs::detect();
    match os {
        RunningOs::Windows => {
            log(&app, "info", "Se necesita permiso de administrador para eliminar la política QoS.");
            let script = windows_clear_script(&proc_name);
            let ps = write_ps1(&script)?;
            let mut full: Vec<String> = ps_base();
            full.push(ps.display().to_string());
            let out = temp_path("netfix_qos_out", "log");
            let child = spawn_capture(&full, &out).map_err(|e| {
                let _ = fs::remove_file(&ps);
                e
            })?;
            let code = finish_capture(child).map_err(|e| {
                let _ = fs::remove_file(&ps);
                e
            })?;
            let _ = fs::remove_file(&ps);
            let output = read_output_file(&out);
            if !output.trim().is_empty() {
                log(&app, "out", output.trim().to_string());
            }
            if code != 0 {
                return Err(format!(
                    "No se pudo eliminar la política (código {code}). ¿Rechazaste el aviso de administrador?"
                ));
            }
            log(&app, "success", format!("Política QoS de {proc_name} eliminada."));
            Ok(QosResult {
                os: "Windows".into(),
                message: "Prioridad eliminada para este programa. Reinicia la aplicación para normalizar su tráfico.".into(),
                needs_restart: true,
            })
        }
        RunningOs::Linux => {
            log(&app, "info", "Se necesita pkexec para eliminar el qdisc tc.");
            let script = linux_clear_script();
            let sh = temp_path("netfix_qos_clear_linux", "sh");
            fs::write(&sh, script).map_err(|e| e.to_string())?;
            let out = temp_path("netfix_qos_out", "log");
            let child = spawn_capture(
                &["pkexec", "sh", sh.display().to_string().as_str()].map(|s| s.to_string()),
                &out,
            )
            .map_err(|e| e.to_string())?;
            let code = finish_capture(child)?;
            let output = read_output_file(&out);
            for line in output.lines() {
                let t = line.trim_end();
                if !t.is_empty() {
                    log(&app, "out", t);
                }
            }
            if code != 0 {
                return Err(format!("pkexec falló (código {code})."));
            }
            Ok(QosResult {
                os: "Linux".into(),
                message: "QoS eliminado: se restauró el qdisc por defecto en la interfaz.".into(),
                needs_restart: false,
            })
        }
        RunningOs::Macos => Err("macOS no tiene política QoS por aplicación que eliminar.".into()),
        RunningOs::Other => Err("Sistema operativo no soportado".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::validate_proc_name;

    #[test]
    fn accepts_plain_names() {
        assert_eq!(validate_proc_name("chrome").unwrap(), "chrome");
        assert_eq!(validate_proc_name("  spotify  ").unwrap(), "spotify");
        assert_eq!(validate_proc_name("my-game_v2.0").unwrap(), "my-game_v2.0");
    }

    #[test]
    fn rejects_empty() {
        assert!(validate_proc_name("").is_err());
        assert!(validate_proc_name("   ").is_err());
    }

    #[test]
    fn rejects_injection() {
        assert!(validate_proc_name("game; rm -rf /").is_err());
        assert!(validate_proc_name("a\"b").is_err());
        assert!(validate_proc_name("a'b").is_err());
        assert!(validate_proc_name("a b").is_err());
        assert!(validate_proc_name("áé").is_err());
        assert!(validate_proc_name(&"a".repeat(65)).is_err());
    }
}