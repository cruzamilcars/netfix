import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";

type Action = "renew_ip" | "flush_dns" | "deep_reset";
type LogLevel = "info" | "cmd" | "out" | "success" | "error" | "warn";
type TabId = "actions" | "diag" | "monitor" | "history" | "qos";

interface Summary {
  action: string;
  ok: boolean;
  steps_ok: number;
  steps_failed: number;
  elapsed_ms: number;
}

interface LogEvent {
  level: LogLevel;
  message: string;
}

interface OsInfo {
  name: string;
  detail: string;
}

interface NetInterface {
  name: string;
  mac: string | null;
  ipv4: string[];
  gateway: string[];
  dns: string[];
}

interface NetworkInfo {
  os: string;
  interfaces: NetInterface[];
}

interface PingResult {
  output: string;
  packets_received: number | null;
  avg_ms: number | null;
}

interface AppTraffic {
  pid: number;
  name: string;
  connections: number;
  remote: string;
  rx: number;
  tx: number;
}

interface TrafficSnapshot {
  apps: AppTraffic[];
  total_rx: number;
  total_tx: number;
  timestamp_ms: number;
}

interface DnsEntry {
  name: string;
  record_type: string;
  value: string;
}

interface BrowserInfo {
  id: string;
  label: string;
  path: string;
}

interface BrowserEntry {
  name: string;
  url: string;
  title: string;
  last_visit: string | null;
}

interface QosResult {
  os: string;
  message: string;
  needs_restart: boolean;
}

const CONFIRM_TEXT: Record<Action, string> = {
  renew_ip:
    "Se liberará tu dirección IP actual y se solicitará una nueva. Tu conexión se interrumpirá unos segundos. Además, el sistema pedirá permisos de administrador.",
  flush_dns:
    "Se vaciará la caché DNS del sistema. El comando podrá pedir permisos de administrador.",
  deep_reset:
    "Se restablecerá la pila de red por completo (Winsock, TCP/IP, DNS, interfaces). Perderás la conexión temporalmente y puede requerirse reiniciar el equipo. ¿Continuar?",
};

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector(sel) as T;

const logBox = $("#log") as HTMLDivElement;
const statusBanner = $("#status-banner") as HTMLDivElement;
const osChip = $("#os-chip") as HTMLSpanElement;
const modal = $("#modal") as HTMLDivElement;
const modalTitle = $("#modal-title") as HTMLHeadingElement;
const modalText = $("#modal-text") as HTMLParagraphElement;
const modalOk = $("#modal-ok") as HTMLButtonElement;
const modalCancel = $("#modal-cancel") as HTMLButtonElement;

let busy = false;
let pendingAction: Action | null = null;
let monitorRunning = false;
let monitorApps: AppTraffic[] = [];
let monitorTotals: { rx: number; tx: number } | null = null;
let monitorSpeed: { rx: number; tx: number } | null = null;
let lastSnap: { rx: number; tx: number; t: number } | null = null;

function stamp(): string {
  return new Date().toLocaleTimeString("es-ES", { hour12: false });
}

function appendLog(level: LogLevel, message: string) {
  const line = document.createElement("div");
  line.className = `log-line log-${level}`;

  const ts = document.createElement("span");
  ts.className = "log-ts";
  ts.textContent = `[${stamp()}]`;

  const msg = document.createElement("span");
  msg.textContent = message;

  line.append(ts, msg);
  logBox.appendChild(line);
  logBox.scrollTop = logBox.scrollHeight;
}

function setBusy(next: boolean) {
  busy = next;
  document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
    btn.disabled = next;
    btn.classList.toggle("opacity-50", next);
    btn.classList.toggle("cursor-not-allowed", next);
    btn.classList.toggle("pointer-events-none", next);
  });
}

function showBanner(state: "running" | "done", ok: boolean, extras?: string) {
  statusBanner.classList.remove("hidden");
  statusBanner.classList.add("flex");
  statusBanner.innerHTML = "";

  if (state === "running") {
    const spinner = document.createElement("span");
    spinner.className = "h-4 w-4 shrink-0 animate-spin rounded-full border-2 border-slate-500 border-t-emerald-400";
    const text = document.createElement("span");
    text.className = "text-slate-300";
    text.textContent = "Ejecutando operación… Se solicitarán permisos de administrador si es necesario.";
    statusBanner.className =
      "mt-5 hidden items-center gap-3 rounded-xl border border-slate-700 bg-slate-900/70 px-4 py-3 text-sm";
    statusBanner.append(spinner, text);
  } else {
    statusBanner.classList.add("flex");
    if (ok) {
      statusBanner.className =
        "mt-5 hidden items-center gap-3 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-300";
    } else {
      statusBanner.className =
        "mt-5 hidden items-center gap-3 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-sm text-rose-300";
    }
    const dot = document.createElement("span");
    dot.className = `h-2 w-2 shrink-0 rounded-full ${ok ? "bg-emerald-400" : "bg-rose-400"}`;
    const text = document.createElement("span");
    text.textContent = extras ?? (ok ? "Operación completada con éxito." : "La operación terminó con errores. Revisa la consola.");
    statusBanner.append(dot, text);
  }
}

function askConfirm(action: Action) {
  pendingAction = action;
  modalTitle.textContent = document.querySelector<HTMLSpanElement>(
    `button[data-action="${action}"] .action-title`
  )!.textContent!;
  modalText.textContent = CONFIRM_TEXT[action];
  modal.classList.add("show");
}

function closeModal() {
  modal.classList.remove("show");
  pendingAction = null;
}

async function run(action: Action) {
  if (busy) return;
  setBusy(true);
  showBanner("running", false);
  appendLog("info", "────────────────────────────────────────");

  try {
    const summary = await invoke<Summary>("net_action", { action });
    if (summary.ok) {
      showBanner(
        "done",
        true,
        `Completado: ${summary.steps_ok} paso(s) OK en ${(summary.elapsed_ms / 1000).toFixed(1)} s.`
      );
    } else {
      showBanner(
        "done",
        false,
        `${summary.steps_ok} paso(s) OK, ${summary.steps_failed} con error. Revisa la consola.`
      );
    }
  } catch (e) {
    appendLog("error", `Error interno al invocar la operación: ${e}`);
    showBanner("done", false);
  } finally {
    setBusy(false);
  }
}

// ────────────────────────── Pestañas ──────────────────────────

function switchTab(tab: TabId) {
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((btn) => {
    btn.classList.toggle("tab-active", btn.dataset.tab === tab);
  });
  document.querySelectorAll<HTMLElement>(".tab-panel").forEach((panel) => {
    panel.classList.toggle("hidden", panel.id !== `tab-${tab}`);
  });
}

document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((btn) => {
  btn.addEventListener("click", () => switchTab(btn.dataset.tab as TabId));
});

// ────────────────────────── Diagnóstico ──────────────────────────

function cardRow(label: string, value: string) {
  const row = document.createElement("div");
  row.className = "flex items-start justify-between gap-3 rounded-lg bg-slate-900/50 px-3 py-2 text-xs";
  const l = document.createElement("span");
  l.className = "shrink-0 text-slate-500";
  l.textContent = label;
  const v = document.createElement("span");
  v.className = "break-all text-right text-slate-200";
  v.textContent = value;
  row.append(l, v);
  return row;
}

async function showNetInfo() {
  const box = $("#netinfo-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const info = await invoke<NetworkInfo>("get_network_info");
    box.innerHTML = "";
    if (info.interfaces.length === 0) {
      box.append(cardRow("Sistema", info.os), cardRow("Estado", "Sin interfaces activas detectadas"));
      return;
    }
    for (const iface of info.interfaces) {
      const h = document.createElement("div");
      h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
      h.textContent = iface.name;
      box.append(h);
      if (iface.mac) box.append(cardRow("MAC", iface.mac));
      box.append(cardRow("IP", iface.ipv4.join(", ") || "—"));
      box.append(cardRow("Gateway", iface.gateway.join(", ") || "—"));
      box.append(cardRow("DNS", iface.dns.join(", ") || "—"));
    }
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
}

function spinnerEl(): HTMLElement {
  const s = document.createElement("span");
  s.className = "inline-block h-4 w-4 animate-spin rounded-full border-2 border-slate-600 border-t-emerald-400";
  return s;
}

function setBtnBusy(btn: HTMLButtonElement, on: boolean) {
  btn.disabled = on;
  btn.textContent = on ? "Ejecutando…" : btn.dataset.idle ?? btn.textContent ?? "";
}

function hostValue(id: string): string {
  const v = $(id) as HTMLInputElement;
  return v.value.trim();
}

async function doPing() {
  const btn = $("#btn-ping") as HTMLButtonElement;
  const box = $("#ping-out") as HTMLDivElement;
  setBtnBusy(btn, true);
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const r = await invoke<PingResult>("ping_host", { host: hostValue("#in-ping-host") });
    box.innerHTML = "";
    const received = r.packets_received ?? 0;
    box.append(cardRow("Paquetes recibidos", `${received} / 4`));
    if (r.avg_ms != null) box.append(cardRow("Latencia media", `${r.avg_ms.toFixed(1)} ms`));
    if (received === 0) box.append(cardRow("Estado", "Sin respuesta — revisa la consola para el detalle."));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function doTrace() {
  const btn = $("#btn-trace") as HTMLButtonElement;
  setBtnBusy(btn, true);
  try {
    await invoke("trace_route", { host: hostValue("#in-trace-host") });
    appendLog("success", "Traceroute finalizado.");
  } catch (e) {
    appendLog("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function doNslookup() {
  const btn = $("#btn-nslookup") as HTMLButtonElement;
  setBtnBusy(btn, true);
  try {
    await invoke("dns_lookup", { host: hostValue("#in-nslookup-host") });
  } catch (e) {
    appendLog("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

// ────────────────────────── Monitor ──────────────────────────

function fmtBytes(n: number): string {
  if (n >= 1073741824) return `${(n / 1073741824).toFixed(2)} GB`;
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${n} B`;
}

function fmtSpeed(n: number): string {
  return `${fmtBytes(n)}/s`;
}

function renderMonitor() {
  const body = $("#mon-body") as HTMLTableSectionElement;
  const totals = $("#mon-totals") as HTMLDivElement;

  totals.innerHTML = "";
  if (monitorRunning && monitorTotals) {
    const rx = document.createElement("span");
    rx.className = "rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-emerald-300";
    rx.textContent = `↓ Recibido: ${fmtBytes(monitorTotals.rx)}${monitorSpeed ? ` · ${fmtSpeed(monitorSpeed.rx)}` : ""}`;
    const tx = document.createElement("span");
    tx.className = "rounded-lg border border-sky-500/30 bg-sky-500/10 px-3 py-1 text-sky-300";
    tx.textContent = `↑ Enviado: ${fmtBytes(monitorTotals.tx)}${monitorSpeed ? ` · ${fmtSpeed(monitorSpeed.tx)}` : ""}`;
    totals.append(rx, tx);
  }

  if (!monitorRunning || monitorApps.length === 0) {
    body.innerHTML = `<tr><td colspan="7" class="px-3 py-6 text-center text-slate-500">${
      monitorRunning ? "Muestreando…" : "El monitor está detenido."
    }</td></tr>`;
    return;
  }

  body.innerHTML = "";
  for (const app of monitorApps) {
    const tr = document.createElement("tr");
    tr.className = "text-xs transition hover:bg-slate-900/50";

    const tdName = document.createElement("td");
    tdName.className = "px-3 py-2 font-medium text-slate-100";
    tdName.textContent = app.name;

    const tdPid = document.createElement("td");
    tdPid.className = "px-3 py-2 text-slate-400";
    tdPid.textContent = String(app.pid);

    const tdConn = document.createElement("td");
    tdConn.className = "px-3 py-2 text-slate-300";
    tdConn.textContent = String(app.connections);

    const tdRemote = document.createElement("td");
    tdRemote.className = "max-w-[260px] truncate px-3 py-2 text-slate-500";
    tdRemote.textContent = app.remote || "—";

    const tdRx = document.createElement("td");
    tdRx.className = "px-3 py-2 text-right text-emerald-400";
    tdRx.textContent = app.rx > 0 ? fmtBytes(app.rx) : "—";

    const tdTx = document.createElement("td");
    tdTx.className = "px-3 py-2 text-right text-sky-400";
    tdTx.textContent = app.tx > 0 ? fmtBytes(app.tx) : "—";

    const tdKill = document.createElement("td");
    tdKill.className = "px-3 py-2 text-right";
    const kill = document.createElement("button");
    kill.className = "rounded border border-rose-500/40 px-2 py-0.5 text-[11px] text-rose-400 transition hover:bg-rose-500/10";
    kill.textContent = "Terminar";
    kill.addEventListener("click", () => {
      void (async () => {
        try {
          await invoke("kill_app", { pid: app.pid });
          appendLog("success", `Proceso ${app.name} (PID ${app.pid}) terminado.`);
        } catch (e) {
          appendLog("error", String(e));
        }
      })();
    });
    tdKill.append(kill);

    tr.append(tdName, tdPid, tdConn, tdRemote, tdRx, tdTx, tdKill);
    body.appendChild(tr);
  }
}

async function startMonitor() {
  const start = $("#btn-mon-start") as HTMLButtonElement;
  const stop = $("#btn-mon-stop") as HTMLButtonElement;
  try {
    await invoke("start_monitor");
    monitorRunning = true;
    start.disabled = true;
    stop.disabled = false;
    renderMonitor();
  } catch (e) {
    appendLog("error", String(e));
  }
}

async function stopMonitor() {
  const start = $("#btn-mon-start") as HTMLButtonElement;
  const stop = $("#btn-mon-stop") as HTMLButtonElement;
  try {
    await invoke("stop_monitor");
    monitorRunning = false;
    monitorTotals = null;
    monitorSpeed = null;
    lastSnap = null;
    monitorApps = [];
    start.disabled = false;
    stop.disabled = true;
    renderMonitor();
  } catch (e) {
    appendLog("error", String(e));
  }
}

// ────────────────────────── Historial ──────────────────────────

async function showDnsCache() {
  const box = $("#dnscache-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const entries = await invoke<DnsEntry[]>("get_dns_cache");
    box.innerHTML = "";
    if (entries.length === 0) {
      box.append(cardRow("Caché", "Vacía o no consultable en este sistema (macOS no la expone)."));
      return;
    }
    for (const e of entries.slice(0, 100)) {
      box.append(cardRow(e.name, [e.record_type, e.value].filter(Boolean).join(" · ")));
    }
    if (entries.length > 100) box.append(cardRow("…", `${entries.length - 100} entradas más`));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
}

async function flushDnsCache() {
  const btn = $("#btn-dnscache-flush") as HTMLButtonElement;
  setBtnBusy(btn, true);
  try {
    const s = await invoke<Summary>("clear_dns_cache");
    appendLog(s.ok ? "success" : "error", s.ok ? "Caché DNS limpiada." : "Falló al limpiar la caché DNS.");
  } catch (e) {
    appendLog("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function loadBrowsers() {
  const box = $("#browsers-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const browsers = await invoke<BrowserInfo[]>("get_browsers");
    box.innerHTML = "";
    if (browsers.length === 0) {
      box.append(cardRow("Navegadores", "Ninguno detectado"));
      return;
    }
    for (const b of browsers) {
      const row = document.createElement("div");
      row.className = "flex items-center justify-between gap-2 rounded-lg bg-slate-900/50 px-3 py-2 text-xs";
      const label = document.createElement("span");
      label.className = "font-medium text-slate-200";
      label.textContent = b.label;
      const actions = document.createElement("div");
      actions.className = "flex gap-2";
      const view = document.createElement("button");
      view.className = "btn-mini";
      view.textContent = "Ver historial";
      view.addEventListener("click", () => void showHistory(b));
      const del = document.createElement("button");
      del.className = "btn-mini btn-mini-danger";
      del.textContent = "Borrar";
      del.addEventListener("click", () => void confirmDeleteHistory(b));
      actions.append(view, del);
      row.append(label, actions);
      box.append(row);
    }
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
}

async function showHistory(b: BrowserInfo) {
  const box = $("#history-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const entries = await invoke<BrowserEntry[]>("browser_history", { browserId: b.id });
    box.innerHTML = "";
    if (entries.length === 0) {
      box.append(cardRow(b.label, "Sin entradas (o base bloqueada por el navegador abierto)."));
      return;
    }
    const h = document.createElement("div");
    h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
    h.textContent = `${b.label} — ${entries.length} entradas`;
    box.append(h);
    for (const e of entries) {
      const row = document.createElement("div");
      row.className = "flex items-start justify-between gap-3 rounded bg-slate-900/40 px-2 py-1";
      const left = document.createElement("div");
      left.className = "min-w-0";
      const url = document.createElement("a");
      url.className = "block truncate text-slate-300 hover:text-cyan-300";
      url.href = e.url;
      url.textContent = e.title || e.url;
      const meta = document.createElement("div");
      meta.className = "truncate text-[11px] text-slate-500";
      meta.textContent = `${e.url} · ${e.last_visit ?? "fecha desconocida"}`;
      left.append(url, meta);
      row.append(left);
      box.append(row);
    }
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
}

async function confirmDeleteHistory(b: BrowserInfo) {
  pendingAction = null;
  modalTitle.textContent = `Borrar historial de ${b.label}`;
  modalText.textContent =
    "Se eliminará la base de historial local de este navegador. Si está abierto, fallará: ciérralo primero. Esta acción no se puede deshacer.";
  modal.classList.add("show");
  const ok = modalOk;
  ok.dataset.action = "delete_browser";
  ok.dataset.browser = b.id;
}

// ────────────────────────── Prioridad (QoS) ──────────────────────────

async function applyQos() {
  const btn = $("#btn-qos-apply") as HTMLButtonElement;
  const box = $("#qos-out") as HTMLDivElement;
  const proc = hostValue("#in-qos-proc");
  if (!proc) {
    appendLog("error", "Indica el nombre del proceso primero.");
    return;
  }
  setBtnBusy(btn, true);
  try {
    const r = await invoke<QosResult>("apply_priority", { processName: proc });
    box.innerHTML = "";
    box.append(cardRow("Prioridad", r.message));
    if (r.needs_restart) appendLog("info", "Reinicia la aplicación marcada para que el cambio surta efecto.");
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function clearQos() {
  const btn = $("#btn-qos-clear") as HTMLButtonElement;
  const box = $("#qos-out") as HTMLDivElement;
  const proc = hostValue("#in-qos-proc");
  if (!proc) {
    appendLog("error", "Indica el nombre del proceso primero.");
    return;
  }
  setBtnBusy(btn, true);
  try {
    const r = await invoke<QosResult>("clear_priority", { processName: proc });
    box.innerHTML = "";
    box.append(cardRow("Prioridad", r.message));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  } finally {
    setBtnBusy(btn, false);
  }
}

// ────────────────────────── Init ──────────────────────────

async function init() {
  await listen<LogEvent>("log", (event) => {
    appendLog(event.payload.level, event.payload.message);
  });

  await listen<TrafficSnapshot>("traffic", (event) => {
    const snap = event.payload;
    monitorApps = snap.apps;
    if (lastSnap && snap.timestamp_ms > lastSnap.t) {
      const dt = (snap.timestamp_ms - lastSnap.t) / 1000;
      monitorSpeed = {
        rx: Math.max(0, (snap.total_rx - lastSnap.rx) / dt),
        tx: Math.max(0, (snap.total_tx - lastSnap.tx) / dt),
      };
    }
    lastSnap = { rx: snap.total_rx, tx: snap.total_tx, t: snap.timestamp_ms };
    monitorTotals = { rx: snap.total_rx, tx: snap.total_tx };
    renderMonitor();
  });

  try {
    const info = await invoke<OsInfo>("get_os_info");
    osChip.textContent = `${info.name} · ${info.detail}`;
    const isWin = info.name === "Windows";
    osChip.classList.toggle("border-emerald-500/40", isWin);
  } catch {
    osChip.textContent = "Sistema no detectado";
  }

  appendLog("info", "NetFix listo. Selecciona una pestaña para comenzar.");
  void loadBrowsers();
}

document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
  btn.addEventListener("click", () => askConfirm(btn.dataset.action as Action));
});

modalOk.addEventListener("click", () => {
  const action = pendingAction;
  if (action) {
    closeModal();
    void run(action);
    return;
  }
  const browserId = modalOk.dataset.browser;
  if (browserId) {
    closeModal();
    delete modalOk.dataset.browser;
    void (async () => {
      try {
        await invoke("delete_browser_history", { browserId });
        appendLog("success", "Historial eliminado. Los navegadores lo recrearán al cerrar.");
      } catch (e) {
        appendLog("error", String(e));
      }
    })();
  }
});

modalCancel.addEventListener("click", closeModal);
modal.addEventListener("click", (e) => {
  if (e.target === modal) closeModal();
});

$("#btn-clear").addEventListener("click", () => {
  logBox.innerHTML = "";
});

// Diagnóstico
$("#btn-netinfo").addEventListener("click", () => void showNetInfo());
$("#btn-ping").addEventListener("click", () => void doPing());
$("#btn-trace").addEventListener("click", () => void doTrace());
$("#btn-nslookup").addEventListener("click", () => void doNslookup());

// Monitor
$("#btn-mon-start").addEventListener("click", () => void startMonitor());
$("#btn-mon-stop").addEventListener("click", () => void stopMonitor());

// Historial
$("#btn-dnscache").addEventListener("click", () => void showDnsCache());
$("#btn-dnscache-flush").addEventListener("click", () => void flushDnsCache());

// Prioridad
$("#btn-qos-apply").addEventListener("click", () => void applyQos());
$("#btn-qos-clear").addEventListener("click", () => void clearQos());

window.addEventListener("DOMContentLoaded", () => {
  void init();
});