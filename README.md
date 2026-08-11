# NetFix

Herramienta de escritorio de código abierto (MIT) para **diagnosticar y reiniciar conexiones de red** en **Windows, macOS y Linux**. Un solo clic para renovar tu IP, vaciar la caché DNS o restablecer la pila de red. Se ejecuta 100 % local: no envía datos a ningún servidor.

## Acciones

| Botón | Windows | macOS | Linux |
|---|---|---|---|
| **Renovar IP** | `ipconfig /release` + `/renew` | `ifconfig <iface> down/up` | `nmcli networking off/on` |
| **Limpiar DNS** | `ipconfig /flushdns` | `dscacheutil -flushcache` + `killall -HUP mDNSResponder` | `resolvectl flush-caches` |
| **Reseteo Profundo** | `netsh winsock reset` + `netsh int ip reset` | `ifconfig down` + DNS + mDNS + `up` | `nmcli networking off` + `flush-caches` + `on` |

Los comandos que lo requieren se ejecutan elevados de forma automática: **UAC** en Windows, **diálogo de administrador** en macOS y **polkit (pkexec)** en Linux. Si el usuario cancela el diálogo, la operación se informa como error en la consola.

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
npm install            # instala dependencias del frontend
npm run tauri dev      # lanza la app en modo desarrollo (hot reload)
```

## Compilar para distribución

```bash
# Windows → NetFix.exe + instalador NSIS (+ MSI)
npm run tauri build

# macOS → NetFix.app + NetFix.dmg
npm run tauri build -- --bundles app,dmg

# Linux → .deb + .rpm + .AppImage (portátil)
npm run tauri build -- --bundles appimage,deb,rpm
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
| macOS | `sudo ifconfig <iface> down/up` | Diálogo de admin (osascript) |
| macOS | `sudo dscacheutil -flushcache`, `sudo killall -HUP mDNSResponder` | Diálogo de admin |
| Linux | `sudo nmcli networking off/on` | pkexec (polkit) |
| Linux | `resolvectl flush-caches` | Intenta sin privilegios; eleva si falla |

La interfaz por defecto en macOS se detecta con `route -n get default` (respaldo: `en0`).

## Estructura

```
netfix/
├── index.html              # Interfaz (HTML + Tailwind CSS)
├── src/main.ts             # Lógica del frontend (invoke + eventos)
├── src/styles.css          # Estilos Tailwind v4
├── src-tauri/
│   ├── src/net_ops.rs      # Backend: detección de OS, comandos y elevación
│   ├── src/lib.rs          # Registro de comandos Tauri
│   └── tauri.conf.json     # Configuración del bundle
└── .github/workflows/release.yml  # CI: build + release multi-plataforma
```

## Licencia

MIT — ver [LICENSE](LICENSE).