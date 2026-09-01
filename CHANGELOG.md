# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [0.6.0] — 2026-09-01

### Añadido
- **Mostrar contraseña Wi-Fi** (`src-tauri/src/wifi.rs:get_wifi_password`, `index.html:147-155`, `src/main.ts:42-53` `showWifiPassword`): botón “Mostrar contraseña” en la card Wi-Fi revela la clave de la red actualmente conectada, oculta por defecto (••••) con toggle Mostrar/Ocultar y botón Copiar. No loguea la clave; avisa si es red abierta.
- Soporte multiplataforma: Windows (`netsh wlan show profile name="SSID" key=clear` + parse `Key Content`/`Contenido de la clave`), macOS (`security find-generic-password -a SSID -w` con fallbacks de servicio `AirPort` y manejo de diálogo del llavero), Linux (`nmcli -s -g psk` y `nmcli connection show`, con mensajes si requiere `sudo`/NetworkManager).

### Seguridad
- Contraseña nunca se registra en consola ni en informe de diagnóstico; UI advierte “No la compartas”. En Windows requiere admin si el perfil no es legible; en macOS requiere autorizar llavero; en Linux puede requerir `sudo` si `nmcli` no tiene permiso.

## [0.5.0] — 2026-08-31

### Corregido
- **Modo sin conexión real**: NetFix ya no muestra “no se pudo obtener acceso a esta página” cuando no hay internet. El bundle ahora es 100% local (`vite base: "./"` → rutas relativas `./assets/...`), sin CDN ni fetch externo, y con fallback `index.html:7-42` + `#load-fallback` que explica el error de WebView.
- Las herramientas de reparación **Renovar IP, Limpiar DNS y Reseteo Profundo** (`src-tauri/src/net_ops.rs:128-260`) funcionan sin internet porque usan comandos del sistema (`ipconfig/netsh`, `ifconfig/dscacheutil`, `nmcli/resolvectl`).

### Añadido
- **Banner “Modo sin conexión”** (`index.html:69-81`) visible solo offline, con botón Ocultar y texto: reparaciones locales siguen disponibles, `ping/traceroute/nslookup` y actualizaciones requieren red.
- **Detección offline elegante** (`src/main.ts:149-210`, `894-960`): `navigator.onLine` + eventos `online/offline`, `isLocalHost()` (localhost/127.0.0.1/10./192.168./172.16-31), hints `data-requires-net` y logs `warn` en `doPing/doTrace/doNslookup` que permiten `127.0.0.1` offline y avisan para hosts externos.
- **Mensajes offline en backend** (`src-tauri/src/admin.rs:108-185`): `check_updates` y `download_latest_release` distinguen error de resolución/timeout (curl 6/7/28) y devuelven `Sin conexión a internet — ... Las herramientas de reparación locales siguen disponibles`; `src/main.ts:1022-1068` hace pre-check offline antes de invocar.

### Cambiado
- `vite.config.ts:9` `base: "./"` para compatibilidad con protocolo `asset` de Tauri offline.
- `src-tauri/tauri.conf.json` y `package.json` a `0.5.0`; `Cargo.toml` sincronizado a `0.5.0` (antes `0.1.0` desalineado).

## [0.4.0] — 2026-08-23

### Añadido
- **Bytes por aplicación en el monitor (Windows)**: sesión ETW del kernel
  (TCP/IP) vía `ferrisetw` acumula ↓/↑ por PID; el monitor muestra el delta de
  cada tick en las columnas Rx/Tx. Requiere ejecutar NetFix como administrador;
  sin ellos el monitor funciona igual (sin Rx/Tx por app).
- **Botón «Reiniciar como administrador»** (Windows, header): relanza la app
  elevada para habilitar ETW y aplicar QoS sin repetir UAC.
- **Buscador de actualizaciones** (footer): consulta GitHub Releases solo cuando
  el usuario lo pide — se mantiene el compromiso de cero llamadas de red por
  cuenta propia.
- Versión de la app visible en el pie.

## [0.3.0] — 2026-08-23

### Añadido
- **Diagnóstico Wi-Fi** (nueva card en Diagnóstico): SSID, BSSID, señal (% en
  Windows / dBm en macOS-Linux), canal, banda (2.4/5/6 GHz), tipo de radio,
  seguridad y velocidades Rx/Tx. Parsers multiidioma (`netsh wlan` es/en,
  `airport -I` en macOS, `iw` en Linux) con 4 tests nuevos (13 en total).
- Archivos de comunidad: CONTRIBUTING.md, CODE_OF_CONDUCT.md, SECURITY.md,
  plantillas de issues/PR y workflow de CI (tests en Windows y Linux).

## [0.2.3] — 2026-08-21

### Corregido
- **Conversión de fechas del historial**: el formateo usaba el mes donde iban los
  minutos (`{m}` duplicado) — las horas/minutos de `ultima_visita` salían mal.
  Detectado por los nuevos tests unitarios.

### Añadido
- **Instancia única**: abrir NetFix dos veces enfoca la ventana existente
  (`tauri-plugin-single-instance`).
- Tests unitarios (9): parseo multiidioma del ping, validación de host,
  conversiones de época WebKit/Firefox/Safari y algoritmo civil UTC.

## [0.2.2] — 2026-08-21

### Corregido
- **QoS Windows**: ahora usa los cmdlets nativos `New-NetQosPolicy` / `Remove-NetQosPolicy`
  en lugar de escribir en el registro con una ruta incorrecta (`...\QoS\QoS\...`).
  Al quitar también limpia las políticas legacy creadas por 0.2.0–0.2.1.
- **Ping**: la latencia media se calcula desde los tiempos individuales
  (`time=`/`tiempo=`/`<1ms`), independiente del idioma del sistema (antes fallaba
  en Windows en inglés).
- **Historial**: las bases SQLite se copian a temp (con `-wal`/`-shm`) antes de
  leerse — ya no falla con el navegador abierto.
- Monitor: los totales Rx/Tx ahora sí se mostraban… no se mostraban en v0.2.0
  (regresión corregida en 0.2.1) y la velocidad ↓/↑ se mantiene estable.

### Añadido
- Validación de host en ping/traceroute/DNS (bloquea inyección de flags como `-v`).
- `traceroute` hace *fallback* a `tracepath` en Linux si no está instalado.
- Consulta DNS hace *fallback* a `host` y luego `getent hosts` en Linux.
- `kill_app` usa `taskkill /F /T` en Windows (más directo que PowerShell).
- Monitor Windows: un único proceso PowerShell persistente emite JSON por línea
  (mucho más ligero que lanzar PS en cada tick).
- QoS Linux: velocidad HTB ajustada a la velocidad real del enlace (sysfs).
- Exportar historial de navegadores a CSV (carpeta Descargas).
- Filtro/búsqueda en tiempo real sobre el historial mostrado.
- Exportar informe de diagnóstico a TXT (estado de red + ping acumulados).
- Copiar consola al portapapeles (botón o `Ctrl+Shift+C`).
- Tabla del monitor ordenable por clic en columnas (nombre, PID, conexiones, Rx, Tx).
- Atajos de teclado: `Ctrl+1..5` cambian de pestaña, `Ctrl+L` limpia la consola.
- La app recuerda tamaño y posición de ventana entre sesiones.

## [0.2.1] — 2026-08-20

### Corregido
- Totales Rx/Tx del monitor que no llegaban a mostrarse en la UI.

### Añadido
- Velocidad de red en vivo (↓/↑ por segundo) junto a los totales del monitor.
- `.cirrus.yml`: alternativa gratuita (OSS) para builds macOS vía Cirrus CI.

## [0.2.0] — 2026-08-18

### Añadido
- Pestaña **Diagnóstico**: estado de red, ping, traceroute (streaming) y consulta DNS.
- Pestaña **Monitor**: tráfico en vivo por aplicación con botón «Terminar».
- Pestaña **Historial**: caché DNS e historial local de Chrome/Edge/Brave/Opera/
  Chromium/Firefox/Safari (ver y borrar).
- Pestaña **Prioridad**: QoS DSCP 46 por aplicación (Windows) y HTB+cgroup (Linux,
  experimental). macOS devuelve error informativo.
- Interfaz rediseñada con 5 pestañas y consola global.

## [0.1.0] — 2026-08-17

### Añadido
- Primera versión: Renovar IP, Limpiar DNS y Reseteo Profundo de Red
  en Windows, macOS y Linux con elevación automática (UAC/osascript/polkit).
