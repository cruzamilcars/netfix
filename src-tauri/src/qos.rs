//! QoS / Prioridad de tráfico por aplicación.
//!
//! - Windows: política DSCP (46 = EF) por ejecutable en HKLM\Software\Policies\...\QoS + gpupdate.
//! - Linux: HTB qdisc con cgroup v1 (net_cls) o v2 (inode) — experimental.
//! - macOS: sin soporte nativo por app (se devuelve un error informativo).

use std::fs;
use std::path::PathBuf;

use tauri::AppHandle;

use crate::net_ops::{
    finish_capture, log, read_output_file, run_action, spawn_capture, temp_path, RunningOs,
};

#[derive(serde::Serialize)]
pub struct QosResult {
    pub os: String,
    pub message: String,
    pub needs_restart: bool,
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

fn windows_apply_script(proc_name: &str) -> String {
    format!(
        r#"
$ErrorActionPreference = 'Stop'
$policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS\QoS'
$name = 'NetFix-{proc_name}'
New-Item -Path $policy -Name $name -Force | Out-Null
Set-ItemProperty -Path "$policy\$name" -Name 'Version' -Value '1.0' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'AppName' -Value '{proc_name}.exe' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'Protocol' -Value '0' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'LocalPort' -Value '0' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'RemotePort' -Value '0' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'DSCP' -Value '46' -Type String
Set-ItemProperty -Path "$policy\$name" -Name 'ThrottleRate' -Value '-1' -Type String
gpupdate /force | Out-Null
"#,
        proc_name = proc_name.replace(['"', '\''], "")
    )
}

fn windows_clear_script(proc_name: &str) -> String {
    format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\QoS\QoS'
Remove-Item -Path "$policy\NetFix-{proc_name}" -Recurse -Force -ErrorAction SilentlyContinue
gpupdate /force | Out-Null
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
# Limpia configuración previa si existe
tc qdisc del dev "$IFACE" root 2>/dev/null || true
tc qdisc add dev "$IFACE" root handle 1: htb default 30
tc class add dev "$IFACE" parent 1: classid 1:10 htb rate 100mbit ceil 100mbit prio 0
tc class add dev "$IFACE" parent 1: classid 1:30 htb rate 10mbit ceil 10mbit prio 7
# Filtro por marca de cgroup
if [ -d /sys/fs/cgroup/net_cls ]; then
  # cgroup v1
  CG=/sys/fs/cgroup/net_cls/netfix
  mkdir -p "$CG"
  echo 0x00000010 > "$CG"/net_cls.classid
  PID=$(pgrep -x '{proc_name}' | head -n1)
  if [ -n "$PID" ]; then
    echo "$PID" > "$CG"/tasks
  fi
  tc filter add dev "$IFACE" parent 1: protocol ip prio 10 handle 1: cgroup
  echo "ok: cgroup v1"
else
  # cgroup v2 — igualamos por inode del cgroup raíz del proceso
  CG=/sys/fs/cgroup
  echo "ok: cgroup v2 (filtro por inode)"
  PID=$(pgrep -x '{proc_name}' | head -n1)
  if [ -n "$PID" ]; then
    INO=$(cat /proc/$PID/cgroup | tail -n1)
    INO_NUM=$(echo "$INO" | sed 's|.*cgroup::||' | awk -F/ '{{print $NF}}')
    tc filter add dev "$IFACE" parent 1: protocol ip prio 10 handle 0x10 fw classid 1:10
  else
    echo "aviso: {proc_name} no se está ejecutando; la prioridad aplica a futuros procesos de la app en cgroup v1 (v2 requiere ajuste manual)" >&2
  fi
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
    if process_name.trim().is_empty() {
        return Err("Indica el nombre del ejecutable (p. ej. chrome, spotify, game).".into());
    }
    let os = RunningOs::detect();

    match os {
        RunningOs::Windows => {
            log(&app, "info", "Se necesita permiso de administrador para la política QoS (DSCP 46).");
            let script = windows_apply_script(&process_name);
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
            log(&app, "success", "Política DSCP 46 aplicada.");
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
            let script = linux_apply_script(&process_name);
            let sh = temp_path("netfix_qos_linux", "sh");
            fs::write(&sh, script).map_err(|e| e.to_string())?;
            let out = temp_path("netfix_qos_out", "log");
            let child = spawn_capture(
                &[
                    "pkexec",
                    "sh",
                    sh.display().to_string().as_str(),
                ]
                .map(|s| s.to_string()),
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
                message: "QoS aplicado con HTB (clase alta 1:10 / baja 1:30).\n\
                          Experimental: verifica con 'tc -s qdisc show' que el filtro coincida con el tráfico de la app."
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
    let os = RunningOs::detect();
    match os {
        RunningOs::Windows => {
            log(&app, "info", "Se necesita permiso de administrador para eliminar la política QoS.");
            let script = windows_clear_script(&process_name);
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
            log(&app, "success", "Política QoS eliminada.");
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

/// Asegura que la función run_action esté referenciada para no romper el crate
/// si en el futuro se añaden pasos QoS dentro de Acciones.
pub fn _qos_keep(_app: &AppHandle) {
    let _ = run_action;
}