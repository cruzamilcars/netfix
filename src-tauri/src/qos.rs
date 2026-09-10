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

use crate::i18n::tr;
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
        return Err(tr("Indica el nombre del ejecutable (p. ej. chrome, spotify, game).", "Enter the executable name (e.g. chrome, spotify, game).").into());
    }
    if trimmed.len() > 64 || !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
        return Err(format!(
            "{}",
            tr(&format!("Nombre de proceso inválido: «{trimmed}». Usa solo letras, números, punto, guion o guion bajo."),
               &format!("Invalid process name: «{trimmed}». Use only letters, numbers, period, hyphen or underscore."))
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
            log(&app, "info", tr("Se necesita permiso de administrador para la política QoS (DSCP 46).", "Administrator permission needed for QoS policy (DSCP 46)."));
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
                    "{}",
                    tr(&format!("La política QoS no se pudo aplicar (código {code}). ¿Rechazaste el aviso de administrador?"),
                       &format!("QoS policy could not be applied (code {code}). Did you decline the admin prompt?"))
                ));
            }
            log(&app, "success", format!("{} {proc_name}.exe.", tr("Política DSCP 46 aplicada a", "DSCP 46 policy applied to")));
            Ok(QosResult {
                os: "Windows".into(),
                message: tr("Prioridad aplicada: el tráfico de este programa se marcará como DSCP 46 (voice/video).\nNota: requiere reiniciar la aplicación (y que el router/hotspot respete DSCP) para surtir efecto pleno.",
                    "Priority applied: this program's traffic will be marked as DSCP 46 (voice/video).\nNote: you need to restart the app (and the router/hotspot must respect DSCP) for full effect.")
                    .into(),
                needs_restart: true,
            })
        }
        RunningOs::Linux => {
            log(&app, "info", tr("Se necesita pkexec para configurar el qdisc tc.", "pkexec is needed to configure the tc qdisc."));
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
                    "{}",
                    tr(&format!("pkexec falló (código {code}). ¿Rechazaste el diálogo de administrador?"),
                       &format!("pkexec failed (code {code}). Did you decline the admin dialog?"))
                ));
            }
            Ok(QosResult {
                os: "Linux".into(),
                message: tr("QoS aplicado con HTB (clase alta 1:10 / baja 1:30), ajustado a la velocidad real del enlace.\nExperimental: en cgroup v1 clasifica por proceso (net_cls); en cgroup v2 (Ubuntu 22.04+/Fedora por defecto) solo se aplica el qdisc base sin clasificación por proceso. Verifica con 'tc -s qdisc show'.",
                    "QoS applied with HTB (high class 1:10 / low 1:30), tuned to actual link speed.\nExperimental: cgroup v1 classifies by process (net_cls); cgroup v2 (Ubuntu 22.04+/Fedora default) only applies the base qdisc without per-process classification. Verify with 'tc -s qdisc show'.")
                    .into(),
                needs_restart: false,
            })
        }
        RunningOs::Macos => Err(
            tr("macOS no permite priorizar tráfico por aplicación de forma nativa sin herramientas de terceros.\nAlternativa: usa una policy service (pf) para marcar DSCP a nivel de red, o prioriza en el router.",
               "macOS does not allow per-application traffic prioritization natively without third-party tools.\nAlternative: use a policy service (pf) to mark DSCP at the network level, or prioritize on the router.")
                .into(),
        ),
        RunningOs::Other => Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
    }
}

#[tauri::command]
pub fn clear_priority(app: AppHandle, process_name: String) -> Result<QosResult, String> {
    let proc_name = validate_proc_name(&process_name)?;
    let os = RunningOs::detect();
    match os {
        RunningOs::Windows => {
            log(&app, "info", tr("Se necesita permiso de administrador para eliminar la política QoS.", "Administrator permission needed to remove the QoS policy."));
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
                    "{}",
                    tr(&format!("No se pudo eliminar la política (código {code}). ¿Rechazaste el aviso de administrador?"),
                       &format!("Could not remove policy (code {code}). Did you decline the admin prompt?"))
                ));
            }
            log(&app, "success", format!("{} {proc_name}.", tr("Política QoS de", "QoS policy for") ));
            Ok(QosResult {
                os: "Windows".into(),
                message: tr("Prioridad eliminada para este programa. Reinicia la aplicación para normalizar su tráfico.",
                    "Priority removed for this program. Restart the app to normalize its traffic.").into(),
                needs_restart: true,
            })
        }
        RunningOs::Linux => {
            log(&app, "info", tr("Se necesita pkexec para eliminar el qdisc tc.", "pkexec is needed to remove the tc qdisc."));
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
                return Err(format!("{}", tr(&format!("pkexec falló (código {code})."), &format!("pkexec failed (code {code})."))));
            }
            Ok(QosResult {
                os: "Linux".into(),
                message: tr("QoS eliminado: se restauró el qdisc por defecto en la interfaz.",
                    "QoS removed: the default qdisc has been restored on the interface.").into(),
                needs_restart: false,
            })
        }
        RunningOs::Macos => Err(tr("macOS no tiene política QoS por aplicación que eliminar.", "macOS has no per-application QoS policy to remove.").into()),
        RunningOs::Other => Err(tr("Sistema operativo no soportado", "Unsupported operating system").into()),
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