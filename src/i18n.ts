/** Minimal ES/EN i18n for the frontend static UI + short dynamic labels.
 *  Console log narratives stay in Spanish (v1 scope, documented).
 *  Backend (Rust) messages stay in Spanish as well.
 */

export type Lang = "es" | "en";

const KEY = "netfix_lang";

const STRINGS = {
  "meta.title": ["NetFix — Restablecer red", "NetFix — Network repair"],
  "header.subtitle": ["Diagnóstico y reinicio de conexiones de red", "Network diagnostics and repair"],
  "lang.toggle": ["EN", "ES"],
  "lang.toggle.aria": ["Cambiar idioma a inglés", "Switch language to Spanish"],
  "shortcuts.help.aria": ["Ver atajos de teclado", "View keyboard shortcuts"],
  "shortcuts.help.title": ["Atajos de teclado", "Keyboard shortcuts"],
  "os.detecting": ["Detectando sistema…", "Detecting system…"],
  "os.unknown": ["Sistema no detectado", "System not detected"],
  "admin.btn": ["⚡ Reiniciar como admin", "⚡ Restart as admin"],
  "admin.btn.title": [
    "Permite ver bytes por aplicación (ETW) y aplicar QoS sin repetir UAC",
    "Allows per-app bytes (ETW) and QoS without repeated UAC prompts",
  ],
  "admin.btn.aria": ["Reiniciar como administrador", "Restart as administrator"],
  "offline.title": ["Modo sin conexión", "Offline mode"],
  "offline.hide.title": ["Ocultar hasta que cambie la conexión", "Hide until the connection changes"],
  "offline.body.html": [
    "<strong>Modo sin conexión</strong> — No hay acceso a internet. Las herramientas de reparación <em>Renovar IP, Limpiar DNS y Reseteo Profundo</em> funcionan igualmente porque usan comandos locales del sistema. <em>Ping, Traceroute, NSLookup</em> y <em>buscar actualizaciones</em> requieren internet.",
    "<strong>Offline mode</strong> — No internet access. The repair tools <em>Renew IP, Flush DNS and Deep Reset</em> still work because they use local system commands. <em>Ping, Traceroute, NSLookup</em> and <em>checking for updates</em> require internet.",
  ],
  "card.ping.desc.html": [
    'Comprueba la latencia hacia un host (4 paquetes). <span class="offline-hint text-amber-300">Requiere internet si el host es externo.</span>',
    'Check latency to a host (4 packets). <span class="offline-hint text-amber-300">Requires internet for external hosts.</span>',
  ],
  "card.trace.desc.html": [
    'Ruta de paquetes hacia el host (hasta 20 saltos, salida en consola). <span class="offline-hint text-amber-300">Requiere internet.</span>',
    'Packet route to the host (up to 20 hops, output in the console). <span class="offline-hint text-amber-300">Requires internet.</span>',
  ],
  "card.dns.desc.html": [
    'Resuelve un nombre de dominio (nslookup). <span class="offline-hint text-amber-300">Requiere internet si el dominio es externo.</span>',
    'Resolve a domain name (nslookup). <span class="offline-hint text-amber-300">Requires internet for external domains.</span>',
  ],
  "monitor.note.html": [
    "En Windows/Linux la tabla muestra conexiones activas; los totales de Rx/Tx son acumulados de la interfaz. En macOS se muestran bytes por proceso vía nettop.",
    "On Windows/Linux the table shows active connections; Rx/Tx totals accumulate per interface. On macOS per-process bytes are shown via nettop.",
  ],
  "qos.win.html": [
    '<strong class="text-slate-300">Windows:</strong> crea una política DSCP 46 (EF) por ejecutable en el registro + <code>gpupdate /force</code>. El router debe respetar el marcado.',
    '<strong class="text-slate-300">Windows:</strong> creates a DSCP 46 (EF) policy per executable in the registry + <code>gpupdate /force</code>. The router must honor the marking.',
  ],
  "qos.linux.html": [
    "<strong class=\"text-slate-300\">Linux:</strong> qdisc HTB con clases alta/baja + cgroup (experimental).",
    "<strong class=\"text-slate-300\">Linux:</strong> HTB qdisc with high/low classes + cgroup (experimental).",
  ],
  "qos.macos.html": [
    "<strong class=\"text-slate-300\">macOS:</strong> no soportado de forma nativa (el botón devolverá un error informativo).",
    "<strong class=\"text-slate-300\">macOS:</strong> not natively supported (the button will return an informational error).",
  ],
  "btn.copy.title": ["Copiar consola (Ctrl+Shift+C)", "Copy console (Ctrl+Shift+C)"],
  "btn.clear.title": ["Limpiar consola (Ctrl+L)", "Clear console (Ctrl+L)"],
  "offline.hide": ["Ocultar", "Hide"],
  "offline.hide.aria": ["Ocultar banner offline", "Hide offline banner"],
  "nav.actions": ["Acciones", "Actions"],
  "nav.diag": ["Diagnóstico", "Diagnostics"],
  "nav.monitor": ["Monitor", "Monitor"],
  "nav.history": ["Historial", "History"],
  "nav.qos": ["Prioridad", "Priority"],
  "nav.aria": ["Navegación principal", "Main navigation"],
  "action.renew.title": ["Renovar IP", "Renew IP"],
  "action.renew.desc": ["Libera y solicita una nueva dirección IP", "Release and request a new IP address"],
  "action.renew.aria": ["Renovar dirección IP", "Renew IP address"],
  "action.flush.title": ["Limpiar DNS (Flush)", "Flush DNS"],
  "action.flush.desc": ["Vacía la caché de resolución DNS", "Clear the DNS resolver cache"],
  "action.flush.aria": ["Limpiar caché DNS", "Flush DNS cache"],
  "action.deep.title": ["Reseteo Profundo de Red", "Deep Network Reset"],
  "action.deep.desc": ["Restablece la pila de red por completo", "Fully reset the network stack"],
  "action.deep.aria": ["Reseteo profundo de red", "Deep network reset"],
  "confirm.renew_ip": [
    "Se liberará tu dirección IP actual y se solicitará una nueva. Tu conexión se interrumpirá unos segundos. Además, el sistema pedirá permisos de administrador.",
    "Your current IP address will be released and a new one requested. Your connection will drop for a few seconds. The system will also ask for administrator permission.",
  ],
  "confirm.flush_dns": [
    "Se vaciará la caché DNS del sistema. El comando podrá pedir permisos de administrador.",
    "The system DNS cache will be flushed. The command may ask for administrator permission.",
  ],
  "confirm.deep_reset": [
    "Se restablecerá la pila de red por completo (Winsock, TCP/IP, DNS, interfaces). Perderás la conexión temporalmente y puede requerirse reiniciar el equipo. ¿Continuar?",
    "The network stack will be fully reset (Winsock, TCP/IP, DNS, interfaces). You will lose connectivity temporarily and a reboot may be required. Continue?",
  ],
  "btn.export_diag": ["Exportar informe (.txt)", "Export report (.txt)"],
  "btn.export_diag.aria": ["Exportar informe de diagnóstico", "Export diagnostics report"],
  "card.netinfo.title": ["Estado de la red", "Network status"],
  "card.netinfo.desc": ["Interfaces activas, IP, puerta de enlace y DNS.", "Active interfaces, IP, gateway and DNS."],
  "btn.netinfo": ["Obtener información", "Get info"],
  "btn.netinfo.aria": ["Obtener información de red", "Get network information"],
  "empty.netinfo": ['Haz clic en "Obtener información" para ver el estado de la red', 'Click "Get info" to see the network status'],
  "card.wifi.title": ["Wi-Fi", "Wi-Fi"],
  "card.wifi.desc": ["SSID, señal, canal, banda, generación Wi-Fi y seguridad del enlace activo.", "SSID, signal, channel, band, Wi-Fi generation and security of the active link."],
  "wifi.gen": ["Generación", "Generation"],
  "wifi.sec.best": ["Muy segura · WPA3", "Very secure · WPA3"],
  "wifi.sec.good": ["Segura · WPA2", "Secure · WPA2"],
  "wifi.sec.fair": ["Mejorable · WPA/OWE", "Fair · WPA/OWE"],
  "wifi.sec.weak": ["Débil · WEP", "Weak · WEP"],
  "wifi.sec.open": ["Abierta · sin cifrado", "Open · no encryption"],
  "btn.wifi": ["Estado Wi-Fi", "Wi-Fi status"],
  "btn.wifi.aria": ["Ver estado Wi-Fi", "View Wi-Fi status"],
  "empty.wifi": ['Haz clic en "Estado Wi-Fi" para ver los datos de la red inalámbrica', 'Click "Wi-Fi status" to see wireless data'],
  "btn.wifi_pwd": ["Mostrar contraseña", "Show password"],
  "btn.wifi_pwd.aria": ["Mostrar contraseña Wi-Fi", "Show Wi-Fi password"],
  "wifi.pwd.hint": [
    "Requiere admin en Windows; llavero en macOS; nmcli en Linux",
    "Requires admin on Windows; keychain on macOS; nmcli on Linux",
  ],
  "wifi.pwd.warn": [
    "La contraseña es sensible. No la compartas y se oculta por defecto.",
    "The password is sensitive. Never share it; hidden by default.",
  ],
  "btn.wifi_scan": ["Escanear canales", "Scan channels"],
  "btn.wifi_scan.aria": ["Escanear redes vecinas y canales", "Scan neighboring networks and channels"],
  "wifi.scan.recommend": ["Recomendación", "Recommendation"],
  "wifi.scan.channel_val": ["Canal {channel} (menor congestión)", "Channel {channel} (least congestion)"],
  "wifi.scan.optimal": [
    "Tu canal actual ya es el menos congestionado",
    "Your current channel is already the least congested",
  ],
  "wifi.scan.few": [
    "Pocos datos: redes vecinas insuficientes para recomendar",
    "Not enough data: too few neighboring networks to recommend",
  ],
  "wifi.scan.none": ["No se encontraron redes", "No networks found"],
  "wifi.scan.th_ssid": ["Red", "Network"],
  "wifi.scan.th_channel": ["Canal", "Channel"],
  "wifi.scan.th_signal": ["Señal", "Signal"],
  "wifi.scan.hidden": ["(oculta)", "(hidden)"],
  "wifi.scan.logged": ["Escaneo: {n} redes vecinas", "Scanned: {n} neighboring networks"],
  "card.ping.title": ["Ping", "Ping"],
  "btn.ping": ["Ping", "Ping"],
  "btn.ping.aria": ["Ejecutar ping", "Run ping"],
  "in.ping.aria": ["Host para ping", "Host to ping"],
  "in.ping.ph": ["ej. google.com", "e.g. google.com"],
  "empty.ping": ["Introduce un host y haz clic en Ping", "Enter a host and click Ping"],
  "card.trace.title": ["Traceroute", "Traceroute"],
  "btn.trace": ["Traceroute", "Traceroute"],
  "btn.trace.aria": ["Ejecutar traceroute", "Run traceroute"],
  "in.trace.aria": ["Host para traceroute", "Host to trace"],
  "card.dns.title": ["Consulta DNS", "DNS lookup"],
  "btn.dns": ["Resolver", "Resolve"],
  "btn.dns.aria": ["Ejecutar consulta DNS", "Run DNS lookup"],
  "card.disk.title": ["Salud de discos", "Disk health"],
  "card.disk.desc": [
    "S.M.A.R.T. de cada disco: detecta fallos de almacenamiento antes de que pierdas datos.",
    "S.M.A.R.T. per disk: catches storage failure before you lose data.",
  ],
  "btn.disk": ["Comprobar discos", "Check disks"],
  "btn.disk.aria": ["Ver salud de discos", "View disk health"],
  "empty.disk": ['Haz clic en "Comprobar discos" para ver el estado S.M.A.R.T.', 'Click "Check disks" to see the S.M.A.R.T. status'],
  "disk.status.ok": ["OK — saludable", "OK — healthy"],
  "disk.status.warning": ["En advertencia — haz copia de seguridad", "Warning — back up your data"],
  "disk.status.failing": ["FALLANDO — sustituye el disco ya", "FAILING — replace this disk now"],
  "disk.status.unknown": ["Sin datos SMART", "No SMART data"],
  "disk.status.unsupported": ["No soportado", "Not supported"],
  "disk.none": ["Sin discos reportados por el sistema", "No disks reported by the system"],
  "disk.unnamed": ["Disco", "Disk"],
  "toast.disk_cached": ["Salud de discos cargada desde caché", "Disk health loaded from cache"],
  "card.battery.title": ["Batería", "Battery"],
  "card.battery.desc": [
    "Capacidad real frente a diseño y ciclos: detecta la degradación antes de que te deje tirado.",
    "Actual vs design capacity and cycle count: catches degradation before it leaves you stranded.",
  ],
  "btn.battery": ["Comprobar batería", "Check battery"],
  "btn.battery.aria": ["Ver salud de batería", "View battery health"],
  "empty.battery": ['Haz clic en "Comprobar batería" para ver su estado', 'Click "Check battery" to see its status'],
  "battery.health": ["Salud", "Health"],
  "battery.cycles": ["ciclos", "cycles"],
  "battery.capacity": ["Capacidad actual / diseño", "Current / design capacity"],
  "battery.status.ok": ["OK — saludable", "OK — healthy"],
  "battery.status.degraded": ["Degradada — planifica el reemplazo", "Degraded — plan a replacement"],
  "battery.status.critical": ["Crítica — reemplaza ya", "Critical — replace now"],
  "battery.status.unknown": ["Sin datos de capacidad", "No capacity data"],
  "battery.absent": ["Sin batería detectada (¿equipo de escritorio?)", "No battery detected (desktop machine?)"],
  "toast.battery_cached": ["Salud de batería cargada desde caché", "Battery health loaded from cache"],
  "card.startup.title": ["Arranque", "Startup"],
  "card.startup.desc": [
    "Programas que se lanzan al iniciar sesión: el bloatware que frena el arranque, a la vista. Puedes deshabilitarlos (HKLM pide admin; en macOS el plist se mueve a backup).",
    "Programs launched at login: the bloatware slowing your boot, out in the open. You can disable them (HKLM needs admin; on macOS the plist moves to backup).",
  ],
  "startup.disable": ["Deshabilitar", "Disable"],
  "startup.disable_confirm": ["¿Seguro?", "Sure?"],
  "startup.disabled": ["Arranque deshabilitado: {name}", "Startup disabled: {name}"],
  "btn.startup": ["Auditar arranque", "Audit startup"],
  "btn.startup.aria": ["Ver programas de arranque", "View startup programs"],
  "empty.startup": ['Haz clic en "Auditar arranque" para ver la lista', 'Click "Audit startup" to see the list'],
  "startup.source.hkcu": ["Registro de usuario (Run)", "User registry (Run)"],
  "startup.source.hklm": ["Registro del equipo (Run)", "Machine registry (Run)"],
  "startup.source.agent_user": ["LaunchAgent de usuario", "User LaunchAgent"],
  "startup.source.agent_system": ["LaunchAgent del sistema", "System LaunchAgent"],
  "startup.source.daemon": ["LaunchDaemon", "LaunchDaemon"],
  "startup.none": ["Sin programas de arranque detectados", "No startup programs detected"],
  "toast.startup_cached": ["Arranque cargado desde caché", "Startup list loaded from cache"],
  "btn.dns_effective": ["Ver DNS efectivo", "Check effective DNS"],
  "btn.dns_effective.aria": ["Ver servidores DNS en uso", "View in-use DNS servers"],
  "escudo.dns_effective.hint": [
    "Lo que el sistema usa ahora, no lo que el perfil promete.",
    "What the system actually uses, not what the profile promises.",
  ],
  "escudo.dns_effective.empty": ['Pulsa "Ver DNS efectivo" para comprobarlo.', 'Click "Check effective DNS" to verify.'],
  "escudo.dns_effective.checking": ["Consultando...", "Querying..."],
  "escudo.dns_effective.none": ["Sin servidores DNS configurados", "No DNS servers configured"],
  "escudo.dns_effective.label": ["DNS efectivo", "Effective DNS"],
  "card.posture.title": ["Postura de seguridad", "Security posture"],
  "card.posture.desc": [
    "Firewall, Defender, UAC, RDP y SMBv1 de un vistazo: lo que miran los atacantes primero. Los controles en riesgo se pueden corregir aquí (Windows, con admin).",
    "Firewall, Defender, UAC, RDP and SMBv1 at a glance: what attackers check first. At-risk controls can be fixed here (Windows, needs admin).",
  ],
  "posture.fix": ["Corregir", "Fix"],
  "posture.fix_confirm": ["¿Seguro?", "Sure?"],
  "posture.fixed": ["{name}: corregido", "{name}: fixed"],
  "btn.posture": ["Auditar seguridad", "Audit security"],
  "btn.posture.aria": ["Ver postura de seguridad", "View security posture"],
  "empty.posture": ['Haz clic en "Auditar seguridad" para ver la postura', 'Click "Audit security" to see the posture'],
  "posture.firewall_domain": ["Cortafuegos (red de dominio)", "Firewall (domain network)"],
  "posture.firewall_private": ["Cortafuegos (red privada)", "Firewall (private network)"],
  "posture.firewall_public": ["Cortafuegos (red pública)", "Firewall (public network)"],
  "posture.firewall_macos": ["Cortafuegos de aplicación", "Application firewall"],
  "posture.defender": ["Defender en tiempo real", "Defender real-time protection"],
  "posture.uac": ["UAC (control de cuentas)", "UAC (account control)"],
  "posture.rdp": ["Escritorio remoto (RDP)", "Remote desktop (RDP)"],
  "posture.smb1": ["SMBv1 (protocolo heredado)", "SMBv1 (legacy protocol)"],
  "posture.sip": ["Protección SIP (integridad del sistema)", "SIP (system integrity protection)"],
  "posture.status.ok": ["OK — protegido", "OK — protected"],
  "posture.status.risk": ["EN RIESGO — revísalo ahora", "AT RISK — review it now"],
  "posture.status.unknown": ["Sin datos (¿requiere admin?)", "No data (admin required?)"],
  "posture.none": ["Sin comprobaciones disponibles", "No checks available"],
  "toast.posture_cached": ["Postura cargada desde caché", "Posture loaded from cache"],
  "card.uptime.title": ["Sistema", "System"],
  "card.uptime.desc": [
    "Tiempo encendido y si hay un reinicio esperando: lo que Windows te va a imponer sin avisar.",
    "Uptime and whether a reboot is pending: what Windows will impose without warning.",
  ],
  "btn.uptime": ["Ver uptime", "Check uptime"],
  "btn.uptime.aria": ["Ver uptime y reinicio pendiente", "View uptime and pending reboot"],
  "empty.uptime": ['Haz clic en "Ver uptime" para consultar', 'Click "Check uptime" to query'],
  "uptime.label": ["Tiempo encendido", "Uptime"],
  "uptime.days": ["{d} días, {h} h", "{d} days, {h} h"],
  "uptime.hours": ["{h} h, {m} min", "{h} h, {m} min"],
  "uptime.mins": ["{m} min", "{m} min"],
  "uptime.unknown": ["Sin datos", "No data"],
  "uptime.reboot_label": ["Reinicio pendiente", "Pending reboot"],
  "uptime.reboot_pending": ["SÍ — hay un reinicio esperando", "YES — a reboot is pending"],
  "uptime.reboot_none": ["No", "No"],
  "toast.uptime_cached": ["Uptime cargado desde caché", "Uptime loaded from cache"],
  "card.hosts.title": ["Archivo hosts", "Hosts file"],
  "card.hosts.desc": [
    "Entradas que secuestran nombres antes del DNS: bancos y updates redirigidos son la señal clásica de hijack.",
    "Entries that hijack names before DNS: redirected banks and updates are the classic hijack signal.",
  ],
  "btn.hosts": ["Auditar hosts", "Audit hosts"],
  "btn.hosts.aria": ["Auditar archivo hosts", "Audit hosts file"],
  "empty.hosts": ['Haz clic en "Auditar hosts" para revisar las entradas', 'Click "Audit hosts" to review entries'],
  "hosts.status.ok": ["OK", "OK"],
  "hosts.status.risk": ["EN RIESGO — hijack posible", "AT RISK — possible hijack"],
  "hosts.status.local_block": ["Bloqueo local (127.0.0.1)", "Local block (127.0.0.1)"],
  "hosts.none": ["Sin entradas", "No entries"],
  "toast.hosts_cached": ["Hosts cargado desde caché", "Hosts loaded from cache"],
  "card.arp.title": ["ARP (capa 2)", "ARP (layer 2)"],
  "card.arp.desc": [
    "Huellas de envenenamiento ARP en tu propia tabla: IPs duplicadas, una MAC anunciando muchas IPs, gateway anómalo.",
    "ARP poisoning fingerprints in your own table: duplicate IPs, one MAC announcing many IPs, anomalous gateway.",
  ],
  "btn.arp": ["Vigilar ARP", "Watch ARP"],
  "btn.arp.aria": ["Vigilar tabla ARP", "Watch ARP table"],
  "empty.arp": ['Haz clic en "Vigilar ARP" para analizar la tabla', 'Click "Watch ARP" to analyze the table'],
  "arp.duplicate_ip": ["IP con dos MACs", "IP with two MACs"],
  "arp.mac_fanout": ["Una MAC anunciando muchas IPs", "One MAC announcing many IPs"],
  "arp.gateway": ["MAC del gateway", "Gateway MAC"],
  "arp.none": ["Sin comprobaciones disponibles", "No checks available"],
  "toast.arp_cached": ["ARP cargado desde caché", "ARP loaded from cache"],
  "card.wol.title": ["Wake-on-LAN", "Wake-on-LAN"],
  "card.wol.desc": [
    "Enciende un equipo dormido de tu red enviando el magic packet UDP a su MAC (el equipo debe tener WoL activo en BIOS/red).",
    "Wake a sleeping machine on your network by sending the UDP magic packet to its MAC (the machine needs WoL enabled in BIOS/network).",
  ],
  "btn.wol": ["Encender", "Wake"],
  "btn.wol.aria": ["Enviar magic packet", "Send magic packet"],
  "in.wol.aria": ["Direccion MAC destino", "Target MAC address"],
  "empty.wol": ["Introduce la MAC del equipo a encender.", "Enter the MAC of the machine to wake."],
  "wol.mac_empty": ["Introduce una direccion MAC.", "Enter a MAC address."],
  "wol.sent": ["Magic packet enviado a {mac}.", "Magic packet sent to {mac}."],
  "wol.sent_to": ["Enviado a", "Sent to"],
  "card.spooler.title": ["Spooler de impresión", "Print spooler"],
  "card.spooler.desc": [
    "Si no imprimes nunca, el servicio corriendo es superficie de ataque sin beneficio (familia PrintNightmare).",
    "If you never print, a running spooler is attack surface with no benefit (PrintNightmare family).",
  ],
  "btn.spooler": ["Consultar spooler", "Check spooler"],
  "btn.spooler.aria": ["Consultar spooler de impresion", "Check print spooler"],
  "empty.spooler": ['Haz clic en "Consultar spooler" para ver el estado', 'Click "Check spooler" to see the status'],
  "spooler.label": ["Spooler", "Spooler"],
  "spooler.running_risk": ["Corriendo — superficie innecesaria si no imprimes", "Running — needless surface if you don't print"],
  "spooler.stopped_ok": ["Detenido — OK", "Stopped — OK"],
  "spooler.unknown": ["Sin datos", "No data"],
  "toast.spooler_cached": ["Spooler cargado desde caché", "Spooler loaded from cache"],
  "card.savedwifi.title": ["Redes guardadas", "Saved networks"],
  "card.savedwifi.desc": [
    "Perfiles Wi-Fi del equipo con su nivel de seguridad: las abiertas o WEP heredadas siguen en la lista.",
    "The machine's Wi-Fi profiles with their security level: legacy open/WEP ones are still listed.",
  ],
  "btn.savedwifi": ["Listar redes", "List networks"],
  "btn.savedwifi.aria": ["Listar redes guardadas", "List saved networks"],
  "empty.savedwifi": ['Haz clic en "Listar redes" para ver los perfiles', 'Click "List networks" to see profiles'],
  "savedwifi.unknown_sec": ["Sin datos de seguridad", "No security data"],
  "savedwifi.none": ["Sin redes guardadas", "No saved networks"],
  "toast.savedwifi_cached": ["Redes cargadas desde caché", "Networks loaded from cache"],
  "card.speed.title": ["Velocidad de internet", "Internet speed"],
  "card.speed.desc": [
    "Throughput real contra un endpoint conocido (Cloudflare): descarga, subida, latencia y jitter. ¿Va lenta tu conexión o es el sitio?",
    "Real throughput against a known endpoint (Cloudflare): download, upload, latency and jitter. Slow connection or slow site?",
  ],
  "btn.speed": ["Medir velocidad", "Measure speed"],
  "btn.speed.aria": ["Medir velocidad completa", "Measure full speed"],
  "empty.speed": ['Haz clic en "Medir velocidad" para medir descarga, subida, latencia y jitter', 'Click "Measure speed" to test download, upload, latency and jitter'],
  "speed.download": ["Descarga", "Download"],
  "speed.upload": ["Subida", "Upload"],
  "speed.latency": ["Latencia", "Latency"],
  "speed.jitter": ["Jitter", "Jitter"],
  "speed.target": ["Destino", "Target"],
  "speed.measured": ["Descarga medida: {mbps} Mbps", "Measured download: {mbps} Mbps"],
  "speed.measured_up": ["Subida medida: {mbps} Mbps", "Measured upload: {mbps} Mbps"],
  "btn.ping_monitor": ["Monitorizar ping", "Monitor ping"],
  "btn.ping_monitor.aria": ["Monitorizar ping con umbrales", "Monitor ping with thresholds"],
  "ping.samples.aria": ["Numero de muestras", "Sample count"],
  "ping.monitor.hint": [
    "Muestras cada segundo con veredicto por pérdida/látencia.",
    "Samples every second with a loss/latency verdict.",
  ],
  "empty.ping_monitor": ["Sin monitorizar todavía.", "Not monitored yet."],
  "pingmon.verdict": ["Veredicto", "Verdict"],
  "pingmon.verdict_ok": ["OK — conexión sana", "OK — healthy connection"],
  "pingmon.verdict_degraded": ["Degradada — pérdida o latencia alta", "Degraded — loss or high latency"],
  "pingmon.verdict_risk": ["EN RIESGO — revísalo ahora", "AT RISK — review it now"],
  "pingmon.verdict_unknown": ["Sin respuesta", "No response"],
  "pingmon.loss": ["Perdida", "Loss"],
  "pingmon.avg": ["Latencia media", "Average latency"],
  "pingmon.range": ["Rango", "Range"],
  "pingmon.done": ["Ping monitor {host}: {verdict}", "Ping monitor {host}: {verdict}"],
  "in.dns.aria": ["Host para consulta DNS", "Host for DNS lookup"],
  "card.monitor.title": ["Tráfico en vivo", "Live traffic"],
  "card.monitor.desc": ["Conexiones activas por aplicación (muestreo cada ~1.6 s).", "Active connections per app (sampled every ~1.6 s)."],
  "btn.mon_start": ["Iniciar monitor", "Start monitor"],
  "btn.mon_start.aria": ["Iniciar monitor de tráfico", "Start traffic monitor"],
  "btn.mon_stop": ["Detener", "Stop"],
  "btn.mon_stop.aria": ["Detener monitor de tráfico", "Stop traffic monitor"],
  "th.app": ["Aplicación", "Application"],
  "th.pid": ["PID", "PID"],
  "th.conns": ["Conexiones", "Connections"],
  "th.remote": ["Destinos remotos", "Remote targets"],
  "empty.monitor": ['El monitor está detenido. Haz clic en "Iniciar monitor" para comenzar.', 'The monitor is stopped. Click "Start monitor" to begin.'],
  "monitor.sampling": ["Muestreando…", "Sampling…"],
  "card.dnscache.title": ["Caché DNS", "DNS cache"],
  "card.dnscache.desc": ["Entradas de resolución que el sistema guarda en memoria.", "Resolver entries the system keeps in memory."],
  "btn.dnscache": ["Ver caché", "View cache"],
  "btn.dnscache.aria": ["Ver caché DNS", "View DNS cache"],
  "btn.dnscache_flush": ["Limpiar caché", "Clear cache"],
  "btn.dnscache_flush.aria": ["Limpiar caché DNS", "Clear DNS cache"],
  "empty.dnscache": ['Haz clic en "Ver caché" para inspeccionar las entradas DNS', 'Click "View cache" to inspect DNS entries'],
  "card.browsers.title": ["Historial de navegadores", "Browser history"],
  "btn.history_csv": ["Exportar CSV", "Export CSV"],
  "btn.history_csv.aria": ["Exportar historial a CSV", "Export history to CSV"],
  "in.history_filter.ph": ["Filtrar por título o URL…", "Filter by title or URL…"],
  "in.history_filter.aria": ["Filtrar historial", "Filter history"],
  "browsers.loading": ["Cargando navegadores…", "Loading browsers…"],
  "card.qos.title": ["Prioridad de tráfico por aplicación", "Per-app traffic priority"],
  "card.qos.desc": [
    "Marca el tráfico de un programa como prioritario (o lo limita). Requiere permisos de administrador.",
    "Mark a program's traffic as priority (or throttle it). Requires administrator permission.",
  ],
  "in.qos.ph": ["Nombre del proceso, ej. chrome, spotify, game", "Process name, e.g. chrome, spotify, game"],
  "in.qos.aria": ["Nombre de proceso para prioridad QoS", "Process name for QoS priority"],
  "btn.qos_apply": ["Aplicar prioridad", "Apply priority"],
  "btn.qos_apply.aria": ["Aplicar prioridad QoS", "Apply QoS priority"],
  "btn.qos_clear": ["Quitar", "Remove"],
  "btn.qos_clear.aria": ["Quitar prioridad QoS", "Remove QoS priority"],
  "console.title": ["Consola de registro", "Log console"],
  "console.aria": ["Consola de registro — clic para expandir o colapsar", "Log console — click to collapse or expand"],
  "console.filter.ph": ["Filtrar logs…", "Filter logs…"],
  "console.filter.aria": ["Filtrar entradas de consola", "Filter console entries"],
  "btn.copy": ["Copiar", "Copy"],
  "btn.copy.aria": ["Copiar consola", "Copy console"],
  "btn.clear": ["Limpiar", "Clear"],
  "btn.clear.aria": ["Limpiar consola", "Clear console"],
  "footer.updates": ["buscar actualizaciones", "check for updates"],
  "footer.oss": [
    "Código abierto (MIT) · 100 % local — no envía datos a ningún servidor",
    "Open source (MIT) · 100% local — sends no data anywhere",
  ],
  "btn.download_update": ["⬇ Descargar última versión", "⬇ Download latest version"],
  "modal.cancel": ["Cancelar", "Cancel"],
  "modal.ok": ["Continuar", "Continue"],
  "shortcuts.title": ["Atajos de teclado", "Keyboard shortcuts"],
  "shortcuts.close.aria": ["Cerrar", "Close"],
  "sc.switch": ["Cambiar de pestaña", "Switch tabs"],
  "sc.clear": ["Limpiar consola", "Clear console"],
  "sc.copy": ["Copiar consola", "Copy console"],
  "sc.collapse": ["Colapsar/expandir consola", "Collapse/expand console"],
  "sc.shortcuts": ["Atajos de teclado", "Keyboard shortcuts"],
  "sc.close": ["Cerrar diálogo", "Close dialog"],
  "btn.running": ["Ejecutando…", "Running…"],
  "pwd.show": ["Mostrar", "Show"],
  "pwd.hide": ["Ocultar", "Hide"],
  "pwd.copied": ["¡Copiada!", "Copied!"],
  "row.status": ["Estado", "Status"],
  "row.error": ["Error", "Error"],
  "row.ssid": ["SSID", "SSID"],
  "row.password": ["Contraseña", "Password"],
  "row.open": ["Red abierta — sin contraseña", "Open network — no password"],
  "row.priority": ["Prioridad", "Priority"],
  "row.cache": ["Caché", "Cache"],
  "row.browsers": ["Navegadores", "Browsers"],
  "row.none": ["Ninguno detectado", "None detected"],
  "toast.done_qos": ["Prioridad QoS aplicada", "QoS priority applied"],
  "toast.cleared_qos": ["Prioridad QoS eliminada", "QoS priority removed"],
  "toast.dns_flushed": ["Caché DNS limpiada", "DNS cache flushed"],
  "toast.console_copied": ["Consola copiada", "Console copied"],
  "toast.diag_exported": ["Informe de diagnóstico exportado", "Diagnostics report exported"],
  "toast.history_csv": ["Historial exportado a CSV", "History exported to CSV"],
  "toast.history_deleted": ["Historial eliminado", "History deleted"],
  "toast.mon_started": ["Monitor de tráfico iniciado", "Traffic monitor started"],
  "toast.mon_stopped": ["Monitor de tráfico detenido", "Traffic monitor stopped"],
  "toast.pwd_copied": ["Contraseña copiada al portapapeles", "Password copied to clipboard"],
  "toast.net_cached": ["Información de red cargada desde caché", "Network info loaded from cache"],
  "toast.wifi_cached": ["Datos Wi-Fi cargados desde caché", "Wi-Fi data loaded from cache"],
  "toast.action_ok": ["Operación completada", "Operation completed"],
  "toast.action_err": ["La operación terminó con errores. Revisa la consola.", "The operation finished with errors. Check the console."],
  "toast.proc_done": ["Proceso terminado", "Process terminated"],
  "toast.copy_fail": ["No se pudo copiar", "Could not copy"],
  "toast.need_proc": ["Indica el nombre del proceso primero", "Enter a process name first"],
  "toast.offline": ["Sin conexión — esta acción requiere internet", "Offline — this action requires internet"],
  "toast.update_avail": ["Nueva versión disponible", "New version available"],
  "toast.up_to_date": ["Ya tienes la última versión", "You already have the latest version"],
  "toast.dev_build_ahead": [
    "Estás en una build de desarrollo más nueva que la última release publicada",
    "You're on a dev build newer than the latest published release",
  ],
  "log.dev_build_ahead": [
    "Build de desarrollo {current}: más nueva que la última release publicada ({latest}). Sin actualización pendiente.",
    "Dev build {current}: newer than the latest published release ({latest}). No pending update.",
  ],
  "toast.dl_ok": ["Actualización descargada correctamente", "Update downloaded successfully"],
  "toast.dl_err": ["Error de descarga", "Download error"],
  "btn.kill": ["Terminar", "Kill"],
  "btn.view_history": ["Ver historial", "View history"],
  "btn.delete": ["Borrar", "Delete"],
  "btn.downloading": ["Descargando…", "Downloading…"],
  "dl.status_bin": ["Descargando binario…", "Downloading binary…"],
  "dl.status_noconn": ["Sin conexión", "Offline"],
  "dl.done": ["¡Descargado en", "Downloaded to"],
  "delhist.title": ["Borrar historial de", "Delete history of"],
  "delhist.text": [
    "Se eliminará la base de historial local de este navegador. Si está abierto, fallará: ciérralo primero. Esta acción no se puede deshacer.",
    "This browser's local history database will be deleted. If it is open it will fail: close it first. This cannot be undone.",
  ],
  "card.browsers.desc": [
    "Bases locales de Chrome, Edge, Brave, Opera, Opera GX, Opera Air, Arc, Dia, Comet, Atlas, Zen, Chromium, Firefox y Safari (se leen en modo solo-lectura). El modo incógnito no deja historial.",
    "Local Chrome, Edge, Brave, Opera, Opera GX, Opera Air, Arc, Dia, Comet, Atlas, Zen, Chromium, Firefox and Safari databases (read-only). Incognito mode leaves no history.",
  ],
  "row.system": ["Sistema", "System"],
  "row.no_iface": ["Sin interfaces activas detectadas", "No active interfaces detected"],
  "row.no_wifi": ["Sin conexión Wi-Fi activa", "No active Wi-Fi connection"],
  "row.signal": ["Señal", "Signal"],
  "row.channel": ["Canal", "Channel"],
  "row.security": ["Seguridad", "Security"],
  "row.speed": ["Velocidad", "Speed"],
  "row.received": ["Paquetes recibidos", "Packets received"],
  "row.avg": ["Latencia media", "Average latency"],
  "row.no_reply": ["Sin respuesta — revisa la consola para el detalle.", "No reply — check the console for details."],
  "row.no_reply_offline": [
    "Sin respuesta (sin conexión a internet) — revisa la consola para el detalle.",
    "No reply (no internet connection) — check the console for details.",
  ],
  "row.no_conn": ["Sin conexión", "No connection"],
  "row.test_needs_net": ["Esta prueba requiere internet. Las herramientas de reparación locales siguen disponibles.", "This test requires internet. Local repair tools remain available."],
  "row.cache_empty": ["Vacía o no consultable en este sistema (macOS no la expone).", "Empty or not queryable on this system (macOS does not expose it)."],
  "row.more_entries": ["entradas más", "more entries"],
  "row.no_history": ["Sin entradas (o base bloqueada por el navegador abierto).", "No entries (or database locked by the open browser)."],
  "row.of": ["de", "of"],
  "row.entries": ["entradas", "entries"],
  "banner.running": [
    "Ejecutando operación… Se solicitarán permisos de administrador si es necesario.",
    "Running operation… Administrator permission will be requested if needed.",
  ],
  "banner.done_ok": ["Operación completada con éxito.", "Operation completed successfully."],
  "banner.done_err": ["La operación terminó con errores. Revisa la consola.", "The operation finished with errors. Check the console."],
  // ── Consola de logs (interpolación con {var} vía tf()) ──
  "log.ready": ["NetFix listo. Selecciona una pestaña para comenzar.", "NetFix ready. Pick a tab to get started."],
  "log.ready_offline": [
    "NetFix listo (modo sin conexión). Las acciones de reparación funcionan sin internet.",
    "NetFix ready (offline mode). Repair actions work without internet.",
  ],
  "log.browsers_fail": ["No se pudo cargar el historial de navegadores.", "Could not load browser history."],
  "log.offline_detected": [
    "Sin conexión a internet detectada — las herramientas de reparación locales siguen disponibles. Ping/Traceroute/NSLookup y actualizaciones requieren internet.",
    "No internet connection detected — local repair tools remain available. Ping/Traceroute/NSLookup and updates require internet.",
  ],
  "log.online_restored": ["Conexión a internet restablecida.", "Internet connection restored."],
  "log.run_separator": ["────────────────────────────────────────", "────────────────────────────────────────"],
  "log.done_steps": [
    "Completado: {steps} paso(s) OK en {secs} s.",
    "Completed: {steps} step(s) OK in {secs} s.",
  ],
  "log.done_partial": [
    "{ok} paso(s) OK, {failed} con error. Revisa la consola.",
    "{ok} step(s) OK, {failed} failed. Check the console.",
  ],
  "log.invoke_error": ["Error interno al invocar la operación: {err}", "Internal error invoking the operation: {err}"],
  "log.needs_proc": ["Indica el nombre del proceso primero.", "Enter the process name first."],
  "log.qos_restart": ["Reinicia la aplicación marcada para que el cambio surta efecto.", "Restart the marked app for the change to take effect."],
  "log.dns_flushed": ["Caché DNS limpiada.", "DNS cache flushed."],
  "log.dns_flush_fail": ["Falló al limpiar la caché DNS.", "Failed to flush the DNS cache."],
  "log.proc_killed": ["Proceso {name} (PID {pid}) terminado.", "Process {name} (PID {pid}) terminated."],
  "log.trace_done": ["Traceroute finalizado.", "Traceroute finished."],
  "log.trace_offline_hint": [
    "Parece que no hay conexión. Las herramientas de reparación locales siguen disponibles.",
    "Looks like there's no connection. Local repair tools remain available.",
  ],
  "log.needs_net": [
    "Sin conexión a internet — {what} requiere internet.",
    "No internet connection — {what} requires internet.",
  ],
  "log.needs_net_ping": ["el ping a \"{host}\"", "pinging \"{host}\""],
  "log.needs_net_trace": ["el traceroute a \"{host}\"", "tracerouting \"{host}\""],
  "log.needs_net_dns": ["la consulta DNS de \"{host}\"", "the DNS lookup for \"{host}\""],
  "log.needs_net_check": ["la búsqueda de actualizaciones", "checking for updates"],
  "log.needs_net_dl": ["la descarga", "the download"],
  "log.gh_unreachable": ["Sin conexión a internet — no se pudo contactar con GitHub.", "No internet — could not reach GitHub."],
  "log.updates_searching": ["Buscando actualizaciones en GitHub Releases…", "Checking GitHub Releases for updates…"],
  "log.update_avail": [
    "Actualización disponible: {latest} (tienes {current}) — descarga en {url}",
    "Update available: {latest} (you have {current}) — download at {url}",
  ],
  "log.up_to_date": ["Estás en la última versión ({current}).", "You're on the latest version ({current})."],
  "log.dl_ok": ["Actualización descargada: {path}", "Update downloaded: {path}"],
  "log.wifi_open": ["Wi-Fi \"{ssid}\" es una red abierta (sin contraseña).", "Wi-Fi \"{ssid}\" is an open network (no password)."],
  "log.wifi_pwd_shown": [
    "Contraseña Wi-Fi revelada en pantalla — no la compartas en capturas.",
    "Wi-Fi password shown on screen — don't share it in screenshots.",
  ],
  "log.wifi_pwd_ok": ["Contraseña de \"{ssid}\" obtenida (oculta por defecto).", "Password for \"{ssid}\" retrieved (hidden by default)."],
  "log.wifi_pwd_copied": ["Contraseña de \"{ssid}\" copiada al portapapeles.", "Password for \"{ssid}\" copied to clipboard."],
  "log.wifi_pwd_copy_fail": ["No se pudo copiar la contraseña.", "Could not copy the password."],
  "log.copy_ok": ["Consola copiada al portapapeles.", "Console copied to clipboard."],
  "log.copy_fail": ["No se pudo copiar la consola.", "Could not copy the console."],
  "log.console_cleared": ["Consola limpiada.", "Console cleared."],
  "log.history_deleted": ["Historial eliminado. Los navegadores lo recrearán al cerrar.", "History deleted. Browsers will recreate it on close."],
  "nav.shield": ["Escudo", "Shield"],
  "card.shield.devices.title": ["Dispositivos en la red", "Network devices"],
  "card.shield.devices.desc": ["Escanea la red local y muestra los dispositivos conectados con su dirección MAC y fabricante.", "Scan the local network and show connected devices with MAC address and vendor."],
  "card.shield.dns.title": ["Perfiles DNS", "DNS profiles"],
  "card.shield.dns.desc": ["Cambia los servidores DNS del sistema. Elige un perfil predefinido o restaura DHCP.", "Change system DNS servers. Choose a preset profile or restore DHCP."],
  "card.shield.router.title": ["Estado del router", "Router status"],
  "card.shield.router.desc": ["Muestra el gateway, modelo del router y latencia de la conexión.", "Shows the gateway, router model, and connection latency."],
  "card.shield.upnp.title": ["Mapeos UPnP", "UPnP mappings"],
  "card.shield.upnp.desc": ["Lista los mapeos de puertos activos en el router (IGD) y permite eliminarlos.", "Lists active port mappings on the router (IGD) and allows deleting them."],
  "btn.shield_scan": ["Escanear", "Scan"],
  "btn.shield_scan.aria": ["Escanear dispositivos", "Scan devices"],
  "btn.shield_router": ["Consultar", "Check"],
  "btn.shield_router.aria": ["Consultar router", "Check router"],
  "btn.shield_upnp": ["Listar", "List"],
  "btn.shield_upnp.aria": ["Listar mapeos UPnP", "List UPnP mappings"],
  "escudo.scanning": ["Escaneando dispositivos...", "Scanning devices..."],
  "escudo.devices_found": ["Dispositivos encontrados", "Devices found"],
  "escudo.no_devices": ["No se encontraron dispositivos.", "No devices found."],
  "escudo.no_scan": ["Pulsa Escanear para descubrir dispositivos.", "Press Scan to discover devices."],
  "escudo.th_ip": ["IP", "IP"],
  "escudo.th_mac": ["MAC", "MAC"],
  "escudo.th_vendor": ["Fabricante", "Vendor"],
  "escudo.loading_dns": ["Cargando perfiles...", "Loading profiles..."],
  "escudo.dns_dhcp": ["DHCP (automático)", "DHCP (automatic)"],
  "escudo.applying_dns": ["Aplicando perfil DNS", "Applying DNS profile"],
  "escudo.checking_router": ["Consultando router...", "Checking router..."],
  "escudo.gateway": ["Gateway", "Gateway"],
  "escudo.router_model": ["Modelo", "Model"],
  "escudo.latency": ["Latencia", "Latency"],
  "escudo.router_ok": ["Router detectado", "Router detected"],
  "escudo.no_router": ["Pulsa Consultar para ver el estado del router.", "Press Check to see router status."],
  "escudo.upnp_scanning": ["Buscando mapeos UPnP...", "Searching UPnP mappings..."],
  "escudo.no_mappings": ["No se encontraron mapeos de puertos.", "No port mappings found."],
  "escudo.no_upnp": ["Pulsa Listar para ver los mapeos de puertos.", "Press List to see port mappings."],
  "escudo.mappings_found": ["Mapeos encontrados", "Mappings found"],
  "escudo.deleting_mapping": ["Eliminando mapeo", "Deleting mapping"],
  "escudo.th_ext_port": ["Puerto ext.", "Ext. port"],
  "escudo.th_proto": ["Proto", "Proto"],
  "escudo.th_internal": ["Interno", "Internal"],
  "escudo.th_desc": ["Descripción", "Description"],
  "card.shield.fritz.title": ["Admin Fritz!Box (TR-064)", "Fritz!Box Admin (TR-064)"],
  "card.shield.fritz.desc": ["Gestiona la configuración Wi-Fi de una Fritz!Box vía TR-064. Requiere la contraseña del router.", "Manage Fritz!Box Wi-Fi configuration via TR-064. Requires the router password."],
  "fritz.password.ph": ["Contraseña Fritz!Box", "Fritz!Box password"],
  "fritz.password.aria": ["Contraseña de la Fritz!Box", "Fritz!Box password"],
  "fritz.ssid.ph": ["Nuevo SSID", "New SSID"],
  "fritz.ssid.aria": ["Nuevo nombre de red Wi-Fi", "New Wi-Fi network name"],
  "fritz.channel.ph": ["Canal", "Channel"],
  "fritz.channel.aria": ["Canal Wi-Fi", "Wi-Fi channel"],
  "fritz.new_pass.ph": ["Nueva contraseña Wi-Fi", "New Wi-Fi password"],
  "fritz.new_pass.aria": ["Nueva contraseña Wi-Fi", "New Wi-Fi password"],
  "btn.fritz_detect": ["Detectar", "Detect"],
  "btn.fritz_detect.aria": ["Detectar Fritz!Box", "Detect Fritz!Box"],
  "btn.fritz_set_ssid": ["SSID", "SSID"],
  "btn.fritz_set_ssid.aria": ["Cambiar SSID", "Change SSID"],
  "btn.fritz_set_channel": ["Canal", "Channel"],
  "btn.fritz_set_channel.aria": ["Cambiar canal", "Change channel"],
  "btn.fritz_set_pass": ["Contraseña", "Password"],
  "btn.fritz_set_pass.aria": ["Cambiar contraseña Wi-Fi", "Change Wi-Fi password"],
  "btn.open_router": ["Abrir panel del router", "Open router panel"],
  "btn.open_router.aria": ["Abrir panel del router en el navegador", "Open router panel in browser"],
  "escudo.fritz.no_detect": ["Introduce la contraseña y pulsa Detectar.", "Enter the password and press Detect."],
  "escudo.fritz.need_pass": ["Introduce la contraseña de la Fritz!Box.", "Enter the Fritz!Box password."],
  "escudo.fritz.detecting": ["Detectando Fritz!Box...", "Detecting Fritz!Box..."],
  "escudo.fritz.not_fritz": ["El gateway no es una Fritz!Box o TR-064 no está habilitado.", "Gateway is not a Fritz!Box or TR-064 is not enabled."],
  "escudo.fritz.need_ssid": ["Introduce el nuevo SSID.", "Enter the new SSID."],
  "escudo.fritz.need_channel": ["Introduce un canal válido (1-165).", "Enter a valid channel (1-165)."],
  "escudo.fritz.need_new_pass": ["Introduce la nueva contraseña (1-63 caracteres).", "Enter the new password (1-63 characters)."],
  "escudo.changing_ssid": ["Cambiando SSID", "Changing SSID"],
  "escudo.changing_channel": ["Cambiando canal", "Changing channel"],
  "escudo.changing_wifi_pass": ["Cambiando contraseña Wi-Fi", "Changing Wi-Fi password"],
  "escudo.opening_router": ["Abriendo panel del router", "Opening router panel"],
} as const;

export type I18nKey = keyof typeof STRINGS;

let current: Lang = "es";

function detect(): Lang {
  try {
    const saved = localStorage.getItem(KEY);
    if (saved === "es" || saved === "en") return saved;
  } catch {
    /* storage unavailable (tests) */
  }
  try {
    if (typeof navigator !== "undefined" && navigator.language.toLowerCase().startsWith("en")) return "en";
  } catch {
    /* ignore */
  }
  return "es";
}

export function getLang(): Lang {
  return current;
}

export function initLang(): Lang {
  current = detect();
  return current;
}

export function setLang(lang: Lang): Lang {
  current = lang;
  try {
    localStorage.setItem(KEY, lang);
  } catch {
    /* storage unavailable */
  }
  return current;
}

export function t(key: I18nKey): string {
  return STRINGS[key][current === "es" ? 0 : 1];
}

/** t() con interpolación: tf("log.proc_killed", { name: "x", pid: 1 }). */
export function tf(key: I18nKey, vars: Record<string, string | number>): string {
  return t(key).replace(/\{(\w+)\}/g, (m, v: string) =>
    Object.prototype.hasOwnProperty.call(vars, v) ? String(vars[v]) : m);
}

/** Apply current language to all static [data-i18n*] nodes. */
export function applyI18n(): void {
  const lang = current;
  document.documentElement.lang = lang;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    const key = el.dataset.i18n as I18nKey | undefined;
    if (key && key in STRINGS) el.textContent = STRINGS[key][lang === "es" ? 0 : 1];
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-aria]").forEach((el) => {
    const key = el.dataset.i18nAria as I18nKey | undefined;
    if (key && key in STRINGS) el.setAttribute("aria-label", STRINGS[key][lang === "es" ? 0 : 1]);
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((el) => {
    const key = el.dataset.i18nTitle as I18nKey | undefined;
    if (key && key in STRINGS) el.setAttribute("title", STRINGS[key][lang === "es" ? 0 : 1]);
  });
  document.querySelectorAll<HTMLInputElement>("[data-i18n-ph]").forEach((el) => {
    const key = el.dataset.i18nPh as I18nKey | undefined;
    if (key && key in STRINGS) el.setAttribute("placeholder", STRINGS[key][lang === "es" ? 0 : 1]);
  });
  document.querySelectorAll<HTMLElement>("[data-i18n-html]").forEach((el) => {
    const key = el.dataset.i18nHtml as I18nKey | undefined;
    if (key && key in STRINGS) el.innerHTML = STRINGS[key][lang === "es" ? 0 : 1];
  });
  document.title = t("meta.title");
  const toggle = document.getElementById("btn-lang");
  if (toggle) {
    toggle.textContent = t("lang.toggle");
    toggle.setAttribute("aria-label", t("lang.toggle.aria"));
    toggle.setAttribute("title", t("lang.toggle.aria"));
  }
}

/** All dictionary keys (for parity tests). */
export function allKeys(): I18nKey[] {
  return Object.keys(STRINGS) as I18nKey[];
}
