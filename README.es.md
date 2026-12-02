# NetFix

Herramienta de escritorio de código abierto (MIT) para **diagnosticar y reiniciar conexiones de red** en **Windows, macOS y Linux**. Renueva tu IP, vacía la caché DNS, restablece la pila de red, monitoriza el tráfico por aplicación, consulta el historial de navegadores y prioriza el tráfico de programas. Se ejecuta 100 % local: no envía datos a ningún servidor.

![Demo de NetFix](docs/demo.gif)

## Características

| Pestaña | Qué hace |
|---|---|
| **Acciones** | Renovar IP, limpiar caché DNS y reseteo profundo de red |
| **Diagnóstico** | Estado de red (interfaces, IP, gateway, DNS), ping, traceroute y consulta DNS |
| **Monitor** | Tráfico en vivo: conexiones por aplicación, destinos remotos, totales Rx/Tx y terminar procesos |
| **Historial** | Caché DNS del sistema y historial local de Chrome, Edge, Brave, Opera, Opera GX, Arc, Zen, Chromium, Firefox y Safari (ver y borrar) |
| **Prioridad** | QoS: marcar el tráfico de un programa como prioritario (DSCP 46 en Windows, HTB+cgroup en Linux) |

## Acciones

| Botón | Windows | macOS | Linux |
|---|---|---|---|
| **Renovar IP** | `ipconfig /release` + `/renew` | `ifconfig <iface> down/up` | `nmcli networking off/on` |
| **Limpiar DNS** | `ipconfig /flushdns` | `dscacheutil -flushcache` + `killall -HUP mDNSResponder` | `resolvectl flush-caches` |
| **Reseteo Profundo** | `netsh winsock reset` + `netsh int ip reset` | `ifconfig down` + DNS + mDNS + `up` | `nmcli networking off` + `flush-caches` + `on` |

Los comandos que lo requieren se ejecutan elevados de forma automática: **UAC** en Windows, **diálogo de administrador** en macOS y **polkit (pkexec)** en Linux. Si el usuario cancela el diálogo, la operación se informa como error en la consola.

## Limitaciones conocidas

- **Historial de navegadores**: las bases se leen en modo solo-lectura; si el navegador está abierto puede que la base esté bloqueada (ciérralo antes de borrar). El modo incógnito **no** deja historial en disco.
- **Caché DNS**: Windows la expone vía `ipconfig /displaydns`; macOS no permite consultarla (solo reiniciarla con permisos); en Linux se muestra la configuración de resolvers de systemd-resolved.
- **QoS — Windows**: la política DSCP se crea en `HKLM\SOFTWARE\Policies\Microsoft\Windows\QoS` y requiere reiniciar la aplicación marcada; el router debe respetar el marcado DSCP para que tenga efecto real.
- **QoS — Linux**: experimental. Configura un qdisc HTB (clase alta 1:10 / baja 1:30) con cgroup v1 (`net_cls.classid`) o un filtro por inode en cgroup v2. Verifica con `tc -s qdisc show`.
- **QoS — macOS**: no soportado de forma nativa; la app devuelve un error informativo.
- **Monitor — Windows**: los totales Rx/Tx vienen de `Get-NetAdapterStatistics` (acumulados desde el arranque del adaptador), no son velocidad instantánea.

## Requisitos para compilar

| Dependencia | Windows | macOS | Linux |
|---|---|---|---|
| Node.js ≥ 18 | ✓ | ✓ | ✓ |
| Rust (rustup) | ✓ | ✓ | ✓ |
| Compilador C / Build Tools | Visual Studio Build Tools (C++) | Xcode Command Line Tools | `build-essential` |
| Librerías webkit | — | — | `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf` |

Instala el toolchain Debian/Ubuntu con:

```bash
sudo apt update && sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf
```

## Desarrollo

```bash
# Prereqs: Node ≥ 18, pnpm ≥ 9, Rust, platform deps (ver tabla completa abajo)
pnpm install            # instala dependencias del frontend
pnpm run tauri dev      # lanza la app en modo desarrollo (hot reload)
```

## Compilar para distribución

```bash
# Windows → NetFix.exe + instalador NSIS (+ MSI)
pnpm run tauri build

# macOS → NetFix.app + NetFix.dmg
pnpm run tauri build -- --bundles app,dmg

# Linux → .deb + .rpm + .AppImage (portátil)
pnpm run tauri build -- --bundles appimage,deb,rpm
```

Artefactos portátiles (descargar y ejecutar, sin instalación):

- **Windows**: `src-tauri\target\release\NetFix.exe` (requiere WebView2, preinstalado en Windows 10/11 actuales).
- **macOS**: `NetFix.app` dentro del `.dmg`.
- **Linux**: el `.AppImage`.

## Comandos internos por OS

| OS | Comando | Elevación |
|---|---|---|
| Windows | `ipconfig /release`, `/renew`, `/flushdns` | `/release` y `/renew` elevados (UAC) |
| Windows | `netsh winsock reset`, `netsh int ip reset` | Elevados (UAC) |
| Windows | `Get-NetTCPConnection` + `Get-Process` (monitor), `ipconfig /displaydns` (historial) | Sin elevación |
| Windows | Registro QoS DSCP + `gpupdate /force` (prioridad) | Elevado (UAC) |
| macOS | `sudo ifconfig <iface> down/up` | Diálogo de admin (osascript) |
| macOS | `sudo dscacheutil -flushcache`, `sudo killall -HUP mDNSResponder` | Diálogo de admin |
| macOS | `nettop -P -l 1` (monitor) | Sin elevación |
| Linux | `sudo nmcli networking off/on` | pkexec (polkit) |
| Linux | `resolvectl flush-caches` | Intenta sin privilegios; eleva si falla |
| Linux | `ss -tunap` + `/proc/net/dev` (monitor) | Sin elevación |
| Linux | `tc` + cgroup (prioridad) | pkexec (polkit) |

La interfaz por defecto en macOS se detecta con `route -n get default` (respaldo: `en0`).

## Estructura

```
netfix/
├── index.html              # Interfaz (HTML + Tailwind CSS, 5 pestañas)
├── src/main.ts             # Lógica del frontend (invoke + eventos)
├── src/styles.css          # Estilos Tailwind v4
├── src-tauri/
│   ├── src/net_ops.rs      # Backend: detección de OS, comandos y elevación
│   ├── src/diag.rs         # Diagnóstico: estado, ping, traceroute, nslookup
│   ├── src/monitor.rs      # Monitor de tráfico en vivo por aplicación
│   ├── src/history.rs      # Caché DNS + historial de navegadores (SQLite)
│   ├── src/qos.rs          # Prioridad de tráfico (DSCP Windows / HTB Linux)
│   ├── src/lib.rs          # Registro de comandos Tauri
│   └── tauri.conf.json     # Configuración del bundle
└── .github/workflows/release.yml  # CI: build + release multi-plataforma
```

## Licencia

MIT — ver [LICENSE](LICENSE).