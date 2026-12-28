# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [0.12.4] - 2026-12-23

Todo el trabajo de Diagnóstico/Seguridad posterior a 0.12.3, en una sola
actualización. Detalle por pieza en las secciones Unreleased siguientes
(se conservan como crónica).

### Seguridad (solo lectura salvo correcciones confirmadas)
- Postura de seguridad con correcciones en dos pasos vía UAC (#25).
- Anti-hijack del archivo hosts (#18), detección de ARP spoofing (#19),
  estado del spooler de impresión (#21).

### Diagnóstico
- Uptime y reinicio pendiente (#17), redes Wi-Fi guardadas con su
  seguridad (#22), monitor de ping con umbrales (#26), test de velocidad
  de descarga (#24), Wake-on-LAN (#20).
- Deshabilitar programas de arranque con confirmación (#23; HKLM con UAC,
  macOS mueve el plist a backup reversible).

## [Unreleased]

### Nuevas funciones
- **Bufferbloat (latencia bajo carga)**: nueva tarjeta en Diagnóstico que
  responde "¿se corta la videollamada cuando alguien descarga?". Mide la
  latencia en reposo (5 muestras de ping a `speed.cloudflare.com`) y
  repite la medición con una descarga real al 100% corriendo en un hilo
  (mismo endpoint Cloudflare del test de velocidad, en bucle hasta
  cortar); el incremento entre ambas se califica A-D con bandas
  inspiradas en el estándar 2025-2026 de Waveform/Ookla (<30 / <100 /
  <300 ms). Reposo sin medible → "Sin datos"; reposo ok pero sin eco
  bajo carga → D (peor caso, sin inventar el número de incremento).
  Throughput real de la carga aplicada reportado como evidencia (None si
  no hubo carga, no 0 inventado). Sin caché, ES/EN, incluido en el
  informe exportado. 4 tests nuevos (bandas de grado, incremento
  clamped/redondeado, % sin división por cero, veredicto completo).
- **Escaneo de redes vecinas y recomendación de canal** (WiFi Analyzer):
  `netsh wlan show networks mode=bssid` lista los BSSID vecinos con
  señal/canal/banda/seguridad y recomienda el mejor canal para la banda
  actual — en 2.4 GHz solo compiten 1/6/11 (los no solapados) y en 5 GHz
  los no-DFS (el detector de radar interrumpe el enlace), eligiendo el de
  menor interferencia (suma de señal de APs con |Δ| ≤ 4 canales). Con <2
  APs en la banda o en 6 GHz devuelve "pocos datos" en vez de inventar.
  Solo Windows (fallo honesto en macOS/Linux, mismo criterio que las
  correcciones de postura); 10 tests nuevos (parser ES/EN multi-BSSID +
  recomendador + códigos de nota).
- **Test de velocidad completo**: subida, latencia y jitter junto a la
  descarga (el estándar 2025-2026 de Ookla/fast.com/Cloudflare; antes
  solo medía descarga). Latencia = promedio de 5 muestras
  `time_starttransfer` contra cuerpo de 0 bytes; jitter = media de las
  variaciones absolutas entre muestras (semejante RFC 3550); subida de
  5 MB contra `__up` de Cloudflare (endpoint verificado en vivo), con
  payload temporal siempre borrado. Con URL propia solo se mide
  descarga: los demás campos vuelven `null` honesto, no cero inventado.
  3 tests nuevos (conversión a ms, jitter, promedio).

### Seguridad
- **SOAP TR-064 roto y con credenciales en %TEMP% (CWE-459, argv expuesto)**:
  `soap_action` escribía el envelope SOAP a un archivo temp y lo enviaba con
  `curl -d <ruta>` **sin el prefijo `@`** — curl trataba la ruta como body
  literal, así que el XML real nunca llegaba al router (toda acción de
  administración fallaba en silencio) y la función era inoperante. Ahora
  `--data-binary @<archivo>`: el envelope viaja de verdad y **el secreto no
  va en argv** del proceso (una WiFi key nueva o el hash de sesión en los
  argumentos de `curl.exe` serían legibles por cualquier proceso del mismo
  usuario desde el Task Manager). Además el archivo `netfix_tr64_body_*.xml`
  con el `SessionID` **nunca se borraba** y quedaba indefinidamente en
  `%TEMP%` (CWE-459): ahora se elimina siempre, incluso si curl falla.
  Test e2e con mock HTTP local: el body que llega al servidor es el envelope
  completo (rojo verificado: con el bug el mock recibía la ruta) y no queda
  ningún `netfix_tr64_body*` tras el request; `build_soap_envelope` extraído
  como función pura testeable.
- **CSP sin `frame-ancestors` (CWE-1021, clickjacking)**: la ventana ya
  declaraba `base-uri`, `form-action` y `object-src` (#36) pero no
  `frame-ancestors`, la única familia que quedaba abierta: sin ella
  cualquier origen puede embeber la ventana en un `<iframe>` si su origen
  es alcanzable desde el navegador (p. ej. la ventana navega a una página
  remota que iframkea `http://ipc.localhost`) → clickjacking de las
  acciones elevadas de la app (capa invisible encima de un botón). Ahora
  `frame-ancestors 'none'` en `app.security.csp` — correcto porque el
  contenido de NetFix siempre es top-level. Detalle que decide si
  funciona: Tauri 2.13 entrega el CSP como **HTTP header**
  (`src/protocol/tauri.rs` → `builder.header("Content-Security-Policy", csp)`),
  no como `<meta>`, y los navegadores ignoran `frame-ancestors` en meta
  por spec. Aserción añadida al test existente `src/csp.test.ts` (patrón
  del repo); rojo verificado retirando la directiva.
- **Comandos elevados sin comillar (CWE-78/CWE-77)**: los tres canales de
  elevación construían la línea de comando sin anclar los argumentos. En
  Windows, `run_windows_elevated` escribía el `.cmd` como
  `@powershell … -File C:\Users\John Smith\…`: cualquier perfil con
  espacios rompía las correcciones de postura, el borrado HKLM de
  arranque y los pasos de red elevados, y un `&`/`|` en un argumento (p.
  ej. el nombre de una entrada de arranque) se ejecutaba como comando
  **elevado** tras el UAC; la ruta del `.cmd` iba sin escapar dentro de
  comillas simples de PowerShell (un `'` en la ruta rompía el script de
  relanzamiento). En macOS, `do shell script` solo comillaba si había
  espacios y **nunca** escapaba `$()`, backticks, `;` o `&` → inyección en
  el shell de administrador. Ahora: `cmd_quote` (comillas dobles +
  `%`→`%%` literal en `.cmd`), `ps_quote` (`'`→`''` para PowerShell,
  también en el relanzamiento elevado y la plantilla DoH) y `sh_quote` (comillas
  simples `'\''` + escape del literal de AppleScript) en los tres
  canales. 5 tests nuevos, incluido uno que **ejecuta** la línea generada
  con ruta con espacios y `&` (falla sin el comillado).
- **CSP de la ventana con tres directives abiertas (CWE-693/CWE-1021)**:
  la política era `default-src 'self'; connect-src …; style-src …; img-src …`
  y `base-uri`, `form-action` y `object-src` **no heredan de `default-src`**
  en CSP2 — quedaban en el valor por defecto (abierto) pese al
  `default-src 'self'`. Un `<base>` inyectado reescribía todas las URLs
  relativas del documento (robo de scripts/recursos) y un `<form>`
  inyectado podía exfiltrar datos a un dominio externo. Ahora:
  `base-uri 'none'` (la app no usa `<base>`), `form-action 'self'`
  (sin `<form>` nativos; los flujos van por JS/Tauri) y `object-src 'none'`
  (más estricto que el `'self'` heredado; sin plugins). Test nuevo
  (`src/csp.test.ts`) que falla con la política anterior y verifica además
  que las protecciones base siguen presentes y sin fuentes comodín.
- **Actualización sin verificar el canal ni el contenido (CWE-494/CWE-754/CWE-22)**:
  `download_latest_release` guardaba en Descargas lo que el canal devolviera.
  Ahora: (1) la URL del asset debe ser `https://` hacia `github.com` /
  `*.githubusercontent.com` — `curl -L` aceptaba `http://`, `file://` o un
  host ajeno si la respuesta o una red hostil redirigía; se añaden
  `--fail --proto =https --proto-redir =https`, de modo que un 404/429 o un
  portal cautivo ya no se firma como descarga correcta (antes `curl` salía
  con 0 y la página de error terminaba como `*_setup.exe`); (2) el nombre
  del asset se sanea contra separadores de ruta, `..` y reservados de
  Windows antes de unirlo a Descargas; (3) la descarga va a un `.part` y
  solo se renombra al archivo definitivo si la cabecera es la firma
  esperada (`MZ` en Windows, ELF en Linux/AppImage) y tiene tamaño > 0 —
  un timeout ya no deja un `.exe` truncado en Descargas. 3 tests nuevos
  (allowlist de URL, nombre de archivo, magia de binario).
- **Inyección XML en SOAP UPnP (CWE-91)**: `upnp_delete_port_mapping`
  validaba `external_port` (u16) pero inyectaba `protocol` crudo al
  cuerpo SOAP (`<NewProtocol>{protocol}</NewProtocol>`). Un mapeo con un
  protocolo manipulado —entrada de un dispositivo en la LAN, la misma
  familia que #11— cerraba el tag e insertaba elementos extra hacia el
  router. Whitelist estricta TCP/UDP (normalizada a mayúsculas) antes de
  construir el body; cualquier otra cosa → error honesto que el frontend
  muestra en log y toast. 2 tests nuevos (aceptación TCP/UDP con
  case-insensitive y trim; rechazo de inyección/basura).
- **XSS en el Escudo (CWE-79)**: toda interpolación de datos de red a
  `innerHTML` en `shield.ts` pasa ahora por `htmlEscape` — entradas ARP
  (IP/MAC/vendedor), descripciones de mapeos UPnP, servidores DNS
  actuales, modelo/gateway del router y el `FritzInfo` de TR-064. Esos
  strings los controla un dispositivo en la LAN (UPnP/SSDP, ARP), y desde
  el webview de Tauri el script inyectado invocaba cualquier comando
  registrado (p. ej. `fritz_get_wifi` para leer la clave Wi-Fi). Los 4
  puntos de `String(e)` en errores también; el resto de sinks ya usaban
  `textContent`/`t()` (#30).

### Añadido
- **Perfiles DNS cifrados (DoH/DoT)** — 3 perfiles nuevos en el escudo DNS (Cloudflare, Quad9, Google) con la plantilla HTTPS del proveedor:
  - Windows: `Set-DnsClientDohServerAddress` con `AutoUpgrade` y `AllowFallbackToUdp=false` — cifrado real sin fallback a UDP plaintext; si falta elevación o el cmdlet no existe, se reporta honestamente en el log en vez de fingir éxito.
  - Linux: `resolvectl dnsovertls <iface> yes` (DoT, el cifrado nativo de systemd-resolved sobre el mismo IP; `revert` lo deshace).
  - macOS: se aplica el DNS plano y se indica dónde activar DoH (Ajustes del Sistema), porque `networksetup` no lo expone.
  - Test: plantillas https://, servidores con IP válida, restore sin plantilla.
- **Monitor de ping con umbrales** — control dentro de la tarjeta Ping: N muestras (5/8/10, cada 1 s) reutilizando el ping existente, con pérdida %, latencia media/mín/máx y veredicto: OK / Degradada (pérdida >0% o ≥80 ms) / En riesgo (pérdida ≥20% o ≥150 ms) / Sin respuesta. Estadísticas puras testeadas por umbral exacto.
- **Correcciones de postura con confirmación** — los checks en riesgo de la tarjeta de postura ahora tienen botón Corregir en dos pasos (armar → confirmar):
  - Windows vía elevación existente (UAC, nunca silencioso): activa el firewall por perfil, reactiva Defender en tiempo real, re-activa UAC, apaga RDP (fDenyTSConnections) y desactiva SMBv1. Whitelist cerrada de scripts fijos por check — nada construido desde la entrada del usuario llega a ejecutarse.
  - macOS/Linux: correcciones no soportadas (error honesto, la auditoría sigue disponible).
  - Tras corregir, la tarjeta se recarga fresca sin caché.
- **Velocidad de descarga** — botón en Diagnóstico que mide throughput real (curl `speed_download`, timeout 30 s) contra el endpoint de Cloudflare (10 MB, sin clave); URL propia opcional validada http(s) sin metacaracteres. Sin caché: cada clic mide de nuevo, porque una medición cacheada miente sobre la red actual.
  - 119 tests Rust (3 nuevos: parseo de velocidad y basura, conversión a Mbps, reglas de URL). Evidencia real: curl en esta máquina devolvió 15403383 B/s (~123 Mbps).
- **Deshabilitar arranque** — botón por fila en la tarjeta de arranque (dos pasos: armar → confirmar):
  - Windows: borra el valor Run (`reg delete /f`); HKCU directo, HKLM vía elevación UAC existente (nunca silencioso).
  - macOS: mueve el plist a `~/Library/Application Support/NetFix/startup-backup/` (reversible renombrando de vuelta), con guard anti-traversal (padre canónico == directorio permitido) y validación estricta del nombre (sin separadores/comillas/control).
  - La lista se refresca al instante tras deshabilitar.
  - 116 tests Rust (3 nuevos: nombres reales aceptados, traversal/inyección rechazados, ruta de plist confinada).
- **Redes guardadas** — nueva tarjeta en Diagnóstico (solo lectura): perfiles Wi-Fi del equipo con su autenticación y nivel de seguridad (mismo criterio que la tarjeta Wi-Fi), incluidos los heredados abiertos/WEP que Windows sigue intentando en automático. Windows vía `netsh wlan show profiles` + `show profile` sin `key=clear` (la contraseña nunca se lee); macOS vía `networksetup -listpreferredwirelessnetworks`; Linux vía `nmcli`. Parsers ES/EN con salidas reales capturadas.
  - 113 tests Rust (4 nuevos: nombres ES reales con dedup, EN con sección de grupo fuera, autenticación ES/EN, lista networksetup).
- **Spooler de impresión** — nueva tarjeta en Diagnóstico (solo lectura): estado del servicio de cola de impresión — si no imprimes nunca, corriendo es superficie de ataque sin beneficio (familia PrintNightmare). Windows vía `sc query` con código numérico locale-independiente (4=RUNNING), macOS vía `launchctl list org.cups.cupsd`, Linux vía `systemctl is-active cups`. Estados desconocidos se reportan como tales, nunca inventados.
  - 109 tests Rust (2 nuevos: parseo sc EN/ES por código numérico, launchctl corriendo/detenido).
- **Wake-on-LAN** — nueva tarjeta en Diagnóstico: envía el magic packet UDP (102 bytes, puerto 9) a la MAC indicada para encender un equipo dormido de la red. La MAC se valida estricta (6 octetos hex en formatos `:`/`-`/`.`/plano; broadcast y multicast rechazados) antes de construir nada.
  - 107 tests Rust (5 nuevos: formatos usuales, rechazo de basura/IPs, broadcast/multicast, estructura canónica del paquete, formato normalizado).
- **ARP (capa 2): detección de spoofing** — nueva tarjeta en Diagnóstico (solo lectura):
  - Huellas del envenenamiento ARP en la propia tabla: misma IP con dos MACs, una MAC anunciando ≥5 IPs (proxy-ARP de herramienta de interceptación), y MAC del gateway ausente o de multicast/broadcast.
  - Windows (`arp -a` multi-interfaz + gateway de ipconfig) y macOS/Linux (`arp -a` BSD sin check de gateway inventado). Broadcast/multicast se excluyen como candidatos.
  - 102 tests Rust (5 nuevos: parser Win-ES/BSD con salidas reales, IP duplicada, abanico, gateway ok/multicast/ausente, tabla limpia todo-ok).
- **Archivo hosts: auditoría anti-hijack** — nueva tarjeta en Diagnóstico (solo lectura):
  - El hijack por hosts redirige bancos/updates/GitHub a IPs privadas antes de que el DNS responda. NetFix lista todas las entradas y marca en riesgo las sensibles (sufijos microsoft/google/github/paypal/bancos/.gov…) apuntando a IP privada/reservada; los bloqueos locales a 127.0.0.1 (tipo adblock) se distinguen como informativos, no riesgo.
  - Windows (`%SystemRoot%\System32\drivers\etc\hosts`) y macOS/Linux (`/etc/hosts`), mismas reglas. Los riesgos aparecen primero en la lista y en el informe exportado.
  - 97 tests Rust (5 nuevos: comentarios/vacíos, hijack sensible clásico, bloqueo local no-riesgo, sensible a IP pública ok, multi-host por línea).
- **Sistema: uptime y reinicio pendiente** — nueva tarjeta en Diagnóstico (solo lectura):
  - "¿Cuándo reinició esto por última vez?" y "¿hay un reinicio esperando que Windows impondrá?" en un clic. Windows vía CIM (`Win32_OperatingSystem.LastBootUpTime`) + claves CBS/WindowsUpdate/PendingFileRenameOperations; macOS vía `kern.boottime` (reinicio pendiente → sin datos, honesto).
  - Valores absurdos (negativos, >10 años) caen en "Sin datos" — nunca se inventa un uptime.
  - 92 tests Rust (3 nuevos: JSON básico, nulls/absurdos, boottime real). Evidencia en máquina Windows: uptime real leído (17494 s) sin CBS pendiente.

### Corregido
- **Escaneo de redes vecinas (#33): el comando `wifi_scan` no estaba
  registrado en `generate_handler`** (importado en `lib.rs` pero ausente
  de la lista), así que el botón "Escanear canales" fallaba en runtime con
  "command not found" y toda la función quedaba como código muerto (los
  warnings de `cargo build` lo delataban: `wifi_scan`, `build_scan`,
  `recommend_channel`, etc. nunca usados). Registrado el comando; los
  warnings de código muerto de `wifi.rs` desaparecen.

## [0.12.3] - 2026-12-18

### Corregido
- **Windows en español: escaneo de dispositivos, gateway y contraseña Wi-Fi rotos** (reportado en uso real):
  - Causa raíz: `read_output_file` usaba `read_to_string` (UTF-8) sobre salidas de consola en CP-850 — cualquier carácter acentuado invalidaba todo el archivo y se leía vacío en silencio: 0 dispositivos, gateway "no detectado" (rompía router/UPnP/Fritz/panel) y contraseña Wi-Fi inexistente.
  - Nuevo `decode_console_output`: UTF-16 BOM → UTF-8 → Latin-1 lossy. El ASCII (IPs/MACs/valores) siempre sobrevive.
  - `parse_arp`: cabeceras localizadas ("Interfaz:"), tipo sin exigir keyword (`dinámico`/`dynamic`), filtro de multicast/reservado (224+).
  - `parse_windows_gateway`: "Puerta de enlace predeterminada" multilínea multi-adaptador, preferencia IPv4 y fallback IPv6 link-local sin zone-id (`fe80::1%3` → `fe80::1`).
  - Contraseña Wi-Fi: la clasificación "red abierta" ahora depende de la línea de autenticación real (`Autenticacion : Abierta` / `Authentication : Open`); sin ella nunca se etiqueta abierta. Corregido el typo `"siguridad"` y el fallback "probablemente abierta" que etiquetaba redes WPA como abiertas.
  - 89 tests Rust (5 nuevos con salidas reales en español: ARP, gateway ES/EN/IPv6-only, auth abierta vs WPA, decodificación CP-850/UTF-16).

## [0.12.2] - 2026-12-12

### Añadido
- **Postura de seguridad** — nueva tarjeta en Diagnóstico (solo lectura):
  - "¿Está seguro mi PC?" con respuesta de un clic sobre los controles que los atacantes revisan primero: firewall por perfil (dominio/privada/pública), Defender en tiempo real (los infostealers lo desactivan primero), UAC, Escritorio remoto expuesto y SMBv1 heredado; en macOS, cortafuegos de aplicación y SIP.
  - Windows vía un solo script CIM/registry (sin admin para la mayoría de checks); macOS vía `socketfilterfw` + `csrutil`. Estado etiquetado ES/EN: *OK — protegido* / *EN RIESGO — revísalo ahora* / *Sin datos*.
  - Anti-obsolescencia: IDs de checks desconocidos se descartan (no pasan crudos a la UI); checks que requieren admin caen en "Sin datos" en vez de fallar.
  - 84 tests Rust (5 nuevos: array completo, descarte de IDs futuros y statuses inválidos, objeto solo y corrupto, socketfilterfw on/off, csrutil on/off). Evidencia real en máquina Windows: 3 perfiles de firewall reportados.
- **DNS efectivo en el Escudo** — responde la pregunta #1 tras aplicar un perfil: ¿se aplicó de verdad, o quedó el DNS del router?
  - Nuevo comando `current_dns_servers`: Windows `netsh interface ip show dns`, macOS `scutil --dns`, Linux `resolvectl dns` con fallback a `/etc/resolv.conf`.
  - Parsers tolerantes a locales (se extraen tokens con forma de IP válida, no palabras clave), dedup conservando orden. Tras aplicar un perfil se refresca automáticamente; también con botón propio. Incluido en la consola.
  - 79 tests Rust (4 nuevos: netsh ES/EN con dedup y rango inválido, scutil v4+v6, resolvectl multi-IP y resolv.conf).

### Seguridad
- **Inyección XML cerrada en la administración Fritz!Box (TR-064)**:
  - `fritz_set_ssid`, `fritz_set_password` y `fritz_set_channel` interpolaban crudos el SSID, la contraseña Wi-Fi y el SSID actual (leído del router) dentro del cuerpo SOAP. Un SSID tipo `x</NewSSID><NewKey>hackeada</NewKey>…` alteraba la configuración que el router aplicaba (inyección XML hacia la config del router), y una WPA key legítima con `&` o `<` rompía el request.
  - Ahora todo valor se escapa con `xml_escape` (`& < > " '`). Sigue sin dependencias nuevas: stdlib puro. 75 tests Rust.
- **Inyección de comandos cerrada en "Abrir panel del router"**:
  - La IP del gateway se parsea de la tabla de rutas del SO (influenciable por un rogue DHCP o entrada envenenada) y antes se interpolaba en `cmd /C start http://{gw}` — un gateway con metacaracteres ejecutaba comandos en el equipo. Ahora un validador estricto (`sanitize_gateway_host`) solo deja pasar IPv4 estricta (4 octetos 0-255, sin rangos absurdos ni IP truncadas), IPv6 (hex + `:`) o hostname RFC-1123 (≥2 etiquetas); cualquier metacaracter de shell rechaza la apertura con mensaje al usuario.
  - La URL ya no pasa por shell: Windows usa `explorer <url>`, macOS `open <url>` (antes usaba `xdg-open`, que no existe en macOS — bug aparte), Linux `xdg-open`. Argumento separado, sin interpolación de comandos.
  - 3 tests nuevos: acepta IPv4/hostname/IPv6 (con y sin brackets), rechaza 10 vectores de metacaracteres (`&calc`, `|`, `%PATH%`, `$HOME`, CRLF...), y rechaza rangos/formas inválidas. 74 tests Rust.

### Añadido
- **Auditoría de arranque (auto-start)** — nueva tarjeta en Diagnóstico:
  - El arranque lento casi siempre es bloatware auto-lanzado y hasta hoy NetFix no lo veía. Windows: claves Run de registro (HKCU + HKLM) vía `reg query`; macOS: jobs launchd (.plist de LaunchAgents/LaunchDaemons, usuario y sistema).
  - Lista con origen etiquetado ES/EN (Registro de usuario / Registro del equipo / LaunchAgent / LaunchDaemon) y comando o ruta de cada entrada, incluida en el informe exportado.
  - SOLO LECTURA por diseño: deshabilitar entradas toca el registro del usuario con admin — ese paso vendrá separado y confirmado.
  - Parsers puros testados con salidas reales (`reg query` es localizable pero el delimitador `REG_SZ` es estable; se filtra la cabecera del hive). 71 tests Rust.
- **Salud de batería** — nueva tarjeta en Diagnóstico:
  - "Mi laptop dura muy poco" casi siempre es degradación de batería y hasta hoy NetFix no la veía. Windows vía WMI/CIM (`BatteryStaticData.DesignedCapacity` vs `BatteryFullChargedCapacity`, `BatteryCycleCount`), macOS vía `system_profiler -json SPPowerDataType` (ciclos, condición localizada).
  - Salud % = capacidad real / diseño con umbrales accionables en ES/EN: *OK — saludable* (≥80%), *Degradada — planifica el reemplazo* (60-79%), *Crítica — reemplaza ya* (<60%). Sin batería (desktop) no es error: "Sin batería detectada". Valores absurdos del SO (>110%) caen en "Sin datos" sin romper. Incluido en el informe exportado.
  - Parsers puros testados: JSON de CIM (con nulls de desktop), `system_profiler` completo y con solo `condition` ("Service Recommended" manda aunque no vengan capacidades), condición localizada ES. 68 tests Rust.
- **Salud de discos (S.M.A.R.T.)** — nueva tarjeta en Diagnóstico:
  - La primera causa de "mi PC va lento / se apaga solo" es un disco muriendo, y hasta hoy NetFix no lo veía. Windows via `Get-PhysicalDisk` (`Healthy`/`Warning`/`Unhealthy`), macOS via `diskutil info -all` (`SMART Status`, localizado ES/EN).
  - Estado etiquetado y accionable en ES/EN: *OK — saludable*, *En advertencia — haz copia de seguridad*, *FALLANDO — sustituye el disco ya*; valores futuros caen en "Sin datos SMART" sin romper (anti-obsolescencia). Incluido en el informe exportado.
  - Parsers puros testados con salidas reales: JSON de `Get-PhysicalDisk` (array y objeto solo), `diskutil` en inglés y español, disco sin SMART, entrada corrupta (no crashea). 60 tests Rust.
- **Wi-Fi: generación (Wi-Fi 7) y nivel de seguridad** (tendencia 2024-2026 — el Wi-Fi 7 llega al hogar):
  - La tarjeta Wi-Fi muestra la generación normalizada junto al tipo de radio crudo (`802.11be` → **Wi-Fi 7**, `802.11ax` → **Wi-Fi 6/6E**, `802.11ac` → **5**, `802.11n` → **4**) y el nivel de seguridad junto a la autenticación (WPA3 → *Muy segura*, WPA2 → *Segura*, WPA/OWE → *Mejorable*, WEP → *Débil*, abierta → *Abierta*), en ES/EN e incluido en el informe exportado.
  - Windows 11 24H2 ya reporta `802.11be` en `netsh` pero el usuario no sabe qué significa; ahora NetFix se lo dice. Sin cambios en `index.html`: el render es dinámico.
- **Escudo: perfiles DNS 2026 — privacidad y anti-anuncios** (tendencia 2024-2026: el DNS se vuelve capa de privacidad):
  - **AdGuard DNS** (`94.140.14.14` / `94.140.15.15`): bloqueo de anuncios y trackers a nivel DNS, sin cuenta.
  - **AdGuard Family** (`94.140.14.15` / `94.140.15.16`): AdGuard + filtro familiar y anti-malware.
  - **Mullvad DNS** (`194.242.2.2` / `193.138.218.74`): sin registros, operado por Mullvad (referencia `mullvad.net/help/dns`).
  - La UI no cambia: `shield.ts` renderiza los perfiles del backend, los 3 nuevos aparecen solos.
- **Historial: soporte para Dia, Comet, Atlas y Opera Air** (tendencia 2025-2026 — el navegador se vuelve agente IA):
  - **Dia** (The Browser Company, sucesor de Arc): Windows (`%LOCALAPPDATA%\Dia\User Data`) y macOS (`~/Library/Application Support/Dia/User Data`). Layout Chromium: se acepta `History` en `Default/` o en la raíz del perfil.
  - **Comet** (Perplexity) y **Atlas** (OpenAI): Chromium con IA integrada; rutas por convención Chromium (`.../Comet/User Data`, `.../Atlas/User Data`). Si alguno no se detecta, confirmar la ruta real en `comet://version` / `atlas://version`.
  - **Opera Air** (Windows): `%APPDATA%\Opera Software\Opera Air Stable`; se acepta `History` en raíz o en `Default/`.
  - Sin builds Linux en 2026-12 (igual que Arc): no se registran candidatos en Linux.

### Corregido
- **Anti-obsolescencia: blindaje de estándares Wi-Fi futuros**:
  - `802.11bn` ya mapea a **Wi-Fi 8 (previsto, ~2028)**; cualquier estándar futuro no reconocido devuelve `None` y la UI muestra el valor crudo en vez de romper.
  - Marcadores con prefijo `11` (`11be`, `11ax`…) para no confundir `be`/`ax` con subcadenas de otras palabras (`Ethernet` → `None`, testeado).
  - 4 tests Rust nuevos (mapeo de generaciones, no-falsos-positivos, niveles de seguridad, enriquecido end-to-end desde salida `netsh`); total Rust: 52.
- **Anti-obsolescencia: CI al día + blindaje de perfiles DNS**:
  - `ci.yml` / `release.yml`: `actions/checkout@v4` → `v5`, `actions/setup-node@v4` → `v5`, `node-version: 20` → `22` (Node 20 EOL abril-2026; 22 LTS activo), `ubuntu-22.04` → `ubuntu-24.04`.
  - `shield.rs`: validador puro `is_valid_ipv4_server()` + test `dns_profiles_sin_deriva` (ids únicos, IPs v4 válidas, etiquetas ES/EN no vacías, `restore` último vacío) — cualquier perfil futuro malformado rompe el build en vez de llegar a producción.
- **Anti-obsolescencia: pnpm como gestor único end-to-end + versión sincronizada**:
  - `src-tauri/tauri.conf.json`: `version` 0.12.1 → 0.12.2 (deriva frente a `package.json`/`Cargo.toml`) y `beforeDevCommand`/`beforeBuildCommand` `npm run …` → `pnpm run …`.
  - CI (`ci.yml`), release (`release.yml`) y `.cirrus.yml`: `npm install` / `npm run build` / `npx tauri` → `pnpm install --frozen-lockfile` / `pnpm run build` / `pnpm exec tauri` (Actions con `pnpm/action-setup@v4`, `setup-node` con caché pnpm).
  - Docs (`README.md`, `README.es.md`, `CONTRIBUTING.md`, plantilla de PR, fallback offline de `index.html`): comandos `npm …` → `pnpm …`.
- **Historial: soporte para Zen, Arc y Opera GX** (tendencia 2025-2026):
  - **Zen Browser** (Firefox-based, en auge): Windows (`%APPDATA%\zen`), macOS (`~/Library/Application Support/zen`) y Linux (`~/.zen` + fallback XDG `~/.config/zen` para ≥1.18.6). Escaneo de perfiles a 2 niveles (cubre `Profiles/<perfil>/places.sqlite`).
  - **Arc** (Chromium): macOS (`.../Arc/User Data`, ruta verificada) y Windows (`%LOCALAPPDATA%\Arc\User Data` por convención Chromium).
  - **Opera GX** (Windows): `%APPDATA%\Opera Software\Opera GX Stable`; se acepta `History` en raíz o en `Default/`.

### Corregido
- **Historial: Opera nunca se detectaba en Windows** — buscaba el perfil en LocalAppData y Opera vive en Roaming (`%APPDATA%\Opera Software\Opera Stable`).
- **Historial: sidecars de borrado en Safari** — se usaba `file_stem` y generaba `History-wal` en vez de `History.db-wal`; ahora se usa el nombre completo del fichero.

## [0.12.2] - 2026-11-30 (publicado 2026-12-12 con el instalador)

### Corregido
- **Toolchain frontend: `tsc --noEmit` en verde + installs reproducibles con pnpm**:
  - `@types/node` añadido a devDependencies — `src/tabs.test.ts` importa `node:fs`/`node:path` y usa `process.cwd()`, y `tsc` fallaba en `main` con 3 errores TS2307/TS2580 (pre-existente, detectado en el ciclo 14).
  - `pnpm-workspace.yaml` con `allowBuilds: esbuild: true` (antes contenía el placeholder sin resolver «set this to true or false», que hacía fallar **todo** `pnpm install`/`pnpm exec` con `ERR_PNPM_IGNORED_BUILDS`). El archivo nunca había sido commiteado; ahora sí.
  - `pnpm-lock.yaml` commiteado (instalaciones reproducibles) y `package-lock.json` (npm) eliminado: pnpm es el gestor exclusivo.
- **Verificación**: `tsc --noEmit` exit 0, vitest 27/27, `vite build` OK, `cargo test` 36/36.

## [0.12.1] — 2026-11-30

### Corregido
- **Escudo: parsing bilingüe ES/EN en Windows + restore DNS en macOS**:
  - Gateway (`windows_gateway`): ahora reconoce «Puerta de enlace predeterminada» además de «Default Gateway» — en Windows en español el estado del router fallaba siempre con «No se detectó gateway».
  - Interfaz (`windows_iface_name`): ahora reconoce «Dirección IPv4» además de «IPv4 Address» — aplicar un perfil DNS fallaba en Windows en español.
  - Latencia del gateway (`parse_avg_ping`): buscaba el literal inexistente «Promedio = » con `strip_prefix` (la línea real es «Mínimo = …, Máximo = …, Media = Xms»); ahora parsea «Media = Xms» (ES) y «Average = Xms» (EN) donde aparezcan en la línea. Antes devolvía `None` siempre.
  - Restore DNS en macOS: ahora pasa la palabra literal `Empty` a `networksetup -setdnsservers` (forma documentada en `man networksetup`); pasar `""` fallaba en macOS vigentes.
- **Tests**: 7 nuevos (gateway ES/EN, interfaz ES/EN, latencia ES/EN, gateway ausente); total Rust: 36.

## [0.12.0] — 2026-09-08

### Añadido
- **Fritz!Box TR-064** (administración Wi-Fi):
  - **Detección**: `detect_fritz` consulta `tr64desc.xml` en el gateway y verifica presencia de Fritz!Box.
  - **Autenticación**: challenge-response MD5 vía `login_sid.lua` (crate `md5`).
  - **Wi-Fi config**: `fritz_get_wifi` (obtiene SSID, canal, encriptación, hidden), `fritz_set_ssid`, `fritz_set_channel`, `fritz_set_password` — todos vía SOAP TR-064.
  - **Abrir panel**: `open_router_panel` abre `http://gateway` en el navegador predeterminado.
  - **Tests**: 4 nuevos (XML extraction, MD5 hash, control URL); total Rust: 29.
- **UI**: card "Admin Fritz!Box (TR-064)" en pestaña Escudo con campos de contraseña, SSID, canal y botón de abrir panel.
- **i18n**: ~20 claves `fritz.*` / `card.shield.fritz.*` / `btn.fritz_*`.

## [0.11.0] — 2026-09-08

### Añadido
- **Escudo de Red Local** (nueva pestaña, Ctrl+6):
  - **Escaneo ARP**: `scan_devices` parsea `arp -a`/`arp -an` en Windows/Linux/macOS y muestra IP, MAC y fabricante. Lookup de ~100 OUIs embebidos (VMware, Intel, Raspberry Pi, TP-Link, Huawei, Cisco, MikroTik, Ubiquiti, etc.).
  - **Perfiles DNS**: 6 perfiles predefinidos (Quad9, Cloudflare Family, Cloudflare, Google, OpenDNS, Restaurar DHCP) con aplicación vía `netsh` (Windows), `resolvectl` (Linux) o `networksetup` (macOS).
  - **Estado del router**: gateway, modelo (vía UPnP `tr64desc.xml`) y latencia (3 pings al gateway).
  - **UPnP IGD**: listado de mapeos de puertos activos vía SOAP y eliminación individual.
  - **Tests Rust**: parseo ARP Windows/Linux, lookup MAC, perfiles DNS (6 tests nuevos; total 25).
- **i18n completo** para la pestaña Escudo (claves `escudo.*`, `card.shield.*`, `btn.shield_*`).
- **Atajos Ctrl+1-6** para 6 pestañas.

## [0.10.0] — 2026-09-08

### Añadido
- **i18n completo ES/EN** (F1 deuda técnica — separación de concerns):
  - **Frontend logs traducidos**: todos los `appendLog()` en los 13 módulos `src/ui/*` ahora usan `t()`/`tf()` de `src/i18n.ts`; ~40 claves `log.*` nuevas en el diccionario.
  - **Backend Rust traducido** (`src-tauri/src/i18n.rs`): estado de idioma global (`AtomicU8`), comando `set_lang` invocado desde el frontend al iniciar y al cambiar idioma; ~50 mensajes en `qos.rs`, `monitor.rs`, `diag.rs`, `admin.rs`, `net_ops.rs` ahora usan `tr()` para mostrar el texto correcto en el idioma seleccionado.
  - **Separación de concerns**: `main.ts` de 1416 a 218 líneas; 13 módulos en `src/ui/` con responsabilidad única (`dom`, `console`, `toasts`, `feedback`, `tabs`, `modal`, `actions`, `diag`, `monitor`, `history`, `qos`, `updates`, `window`).
  - **Paridad de claves**: test `src/i18n.test.ts` valida que cada clave exista en ES y EN.

### Corregido
- Imports no usados (`tf` en `main.ts`, `history.ts`) limpiados tras la migración.

## [0.9.0] — 2026-09-07

### Añadido
- **Rediseño visual completo — dirección "consola de instrumento"** (`src/styles.css`, `index.html`):
  - **Nueva paleta**: fondo en tinta grafito `#0a0e16`; escala `slate` de Tailwind remapeada vía `@theme` en `src/styles.css` a tonos navy-ink, así todas las utilidades (estáticas y las generadas por `main.ts`) re-mapean solas sin tocar HTML dinámico.
  - **Acento primario volt lime `#a9f241`** (texto oscuro encima) para la pestaña activa y la acción de confirmación del modal; semánticos info `#4fc3f7`, ok `#3dd68c`, warn `#f2b64c`, danger `#f2705f`.
  - **Tipografía de instrumento IBM Plex Sans/Mono** (weights 400-700) servida offline desde `@fontsource/*` (subset latin, ~260 KB); mono para chips, consola, footer y version.
  - **Header único sticky**: brand + pestañas en una sola barra con `backdrop-blur`, textura de puntos enmascarada y glow volt en el logotipo; pestaña activa como pill volt lime con resplandor.
  - **Atmósfera**: glows radiales fijos sobre el fondo (volt/info/ok) + `::selection` en volt; `:focus-visible` volt; `prefers-reduced-motion` respetado.
- **Verificación visual programática**: escaneo de estilos computados con Playwright/Edge headless sobre `dist/` (fuentes, sticky, pill activa, glows, texturas) antes de empaquetar.

### Corregido
- El header perdía `position: sticky` al definir `.site-header { position: relative }` en CSS (pisa la utilidad de Tailwind). Eliminada la regla; el fijado queda a cargo de las utilidades.

## [0.8.1] — 2026-09-03

### Corregido
- **Clic en pestañas no cambiaba de vista** (regresión introducida en v0.7.0): la reescritura UI/UX perdió el event listener `click` de `[data-tab]`; solo sobrevivieron los atajos `Ctrl+1-5`. Ahora se usa delegación de eventos sobre el `[role=tablist]` (inmune a re-renders) `src/main.ts`.
- **Test DOM de regresión** (`src/tabs.test.ts`, happy-dom): carga `index.html` + `main.ts` reales y verifica que el clic en cada pestaña activa su panel, actualiza `aria-selected` y que `Ctrl+4` sigue cambiando a Historial. Total frontend: 27 tests.

## [0.8.0] — 2026-09-03

### Añadido
- **Idioma ES/EN** (`src/i18n.ts`, `index.html`, `src/main.ts`): toggle EN/ES en el header con persistencia (`localStorage netfix_lang`) y detección inicial por `navigator.language`. Cubre toda la UI estática (vía `data-i18n`/`data-i18n-aria`/`data-i18n-title`/`data-i18n-ph`/`data-i18n-html`), diálogos de confirmación, labels de tarjetas, toasts y timestamps relativos ("ahora"/"now"). Alcance v1: los logs de consola y mensajes del backend Rust siguen en español.
- **Vitest frontend** (`npm test`): 24 tests en `src/utils/*.test.ts` + `src/i18n.test.ts` (paridad de claves ES/EN incluida).
- **Tests QoS** (`src-tauri/src/qos.rs`): 3 tests nuevos para `validate_proc_name` (nombres válidos, vacíos, inyección). Total Rust: 19.

### Cambiado
- **Split de `main.ts` (fase 1)**: tipos a `src/types.ts`; `debounce`/caché TTL/dedup a `src/utils/async.ts`; `fmtBytes`/`fmtSpeed`/`csvEscape`/`relativeTime` a `src/utils/format.ts`; `isLocalHost` a `src/utils/net.ts`. Sin cambios de comportamiento; `main.ts` conserva wrappers con la misma firma.
- **QoS Linux**: el mensaje de éxito ahora advierte el límite en cgroup v2 (Ubuntu 22.04+/Fedora: solo qdisc base, sin clasificación por proceso). Alternativa evaluada para v2: match por cgroupv2 en nftables + fwmark — documentada como trabajo futuro, no implementada (requiere nftables + gestión de cgroups por app).
- **README**: badge y texto de tests actualizados (19 Rust + 24 Vitest).

### Corregido
- **`setBtnBusy` dejaba botones en "Ejecutando…"**: restauraba `dataset.idle` que nunca se guardaba. Ahora guarda el label previo (respetando el span `data-i18n`) y lo restaura al terminar. También respeta el idioma activo.

## [0.7.0] — 2026-09-01

### Mejorado
- **Toast notifications** (`src/main.ts:164-193`): sistema de notificaciones flotantes con 4 niveles (success/error/info/warn), animación de entrada/salida, auto-dismiss a 4s, botón cerrar. Reemplaza mensajes无声 en la consola para feedback inmediato.
- **Barra de progreso global** (`index.html:44-46`, `src/styles.css:117-132`): barra animada debajo del header que aparece durante operaciones largas (diagnóstico, QoS, actualizaciones). Se oculta automáticamente al completar.
- **Consola colapsable** (`index.html:265-288`, `src/styles.css:148-172`): header clickeable con icono de rotación, estado guardado en memoria. Reducción de espacio cuando está colapsada.
- **Filtro de consola** (`index.html:277`): input de búsqueda en el header de consola con debounce de 150ms. Filtra logs por contenido en tiempo real.
- **Contador de logs** (`index.html:273`): badge con el número total de entradas en consola.
- **Timestamps relativos** (`src/main.ts:155-161`): los logs muestran "ahora", "hace 5s", "hace 2m" en vez de timestamps absolutos. Timestamp completo visible al hacer hover.
- **Iconos de nivel de log** (`src/main.ts:141-148`, `src/styles.css:186-192`): iconos visuales por nivel (ℹ info, ▸ cmd, ✓ success, ✗ error, ⚠ warn) para escaneo rápido.
- **Status badges en cards** (`src/styles.css:50-65`): badges animados (✓/✗/…) en las cards de acción tras ejecutar, con feedback visual inmediato.
- **Animaciones en tabs** (`src/styles.css:38-49`, `src/main.ts:370-382`): transición fade-in al cambiar de pestaña, indicador animado en el tab activo.
- **Card hover mejorado** (`src/styles.css:13-31`): scale sutil (1.01), translateY (-2px), glow effect con color de la card, scale en iconos.
- **Stagger animations** (`src/styles.css:252-263`): las cards de acción aparecen con animación escalonada al cargar.
- **Empty states** (`index.html`): placeholders descriptivos con iconos para netinfo, wifi, ping, monitor, DNS cache, y navegadores cuando no hay datos.
- **Modal animado** (`src/styles.css:218-233`): backdrop blur con fade-in, card con scale+slide desde abajo.
- **Shortcuts overlay** (`index.html:311-328`, `src/styles.css:237-251`): panel con F1 que muestra todos los atajos disponibles con estilo kbd.
- **Reduced motion** (`src/styles.css:269-279`): respeta `prefers-reduced-motion` del sistema, desactivando animaciones.

### Accesibilidad
- **ARIA labels** (`index.html`): todos los botones e inputs tienen `aria-label` descriptivo.
- **Roles ARIA** (`index.html`): `role="tablist"`, `role="tab"`, `role="tabpanel"`, `role="dialog"`, `role="status"`, `role="alert"`.
- **Focus visible** (`src/styles.css:257-262`): outline visible en cyan para todos los elementos interactivos al navegar con teclado.
- **Keyboard navigation** (`index.html:65`): botón de ayuda de atajos en el header.
- **Console ARIA** (`index.html:267`): `aria-expanded`, `aria-controls` en la consola colapsable.

### Rendimiento
- **Debounce** (`src/main.ts:150-157`): Ping, Traceroute, NSLookup, filtro de consola y historial tienen debounce de 300ms/150ms para evitar llamadas duplicadas.
- **Cache de resultados** (`src/main.ts:163-171`): Network info y Wi-Fi info se cachean 30s para evitar re-llamadas al backend.
- **Request deduplication** (`src/main.ts:173-179`): si un botón se clickea múltiples veces, solo ejecuta una llamada al backend.
- **Virtual scrolling** (`src/main.ts:241-244`): consola limita a 500 entradas visibles, el resto se archiva.

### Atajos de teclado
- `Ctrl+1`–`Ctrl+5`: cambiar de pestaña
- `Ctrl+L`: limpiar consola
- `Ctrl+Shift+C`: copiar consola
- `Ctrl+``: colapsar/expandir consola
- `F1`: mostrar/ocultar panel de atajos
- `Esc`: cerrar diálogo o overlay activo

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
