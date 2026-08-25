import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize, LogicalPosition } from "@tauri-apps/api/dpi";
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

interface WifiInfo {
  connected: boolean;
  ssid: string | null;
  bssid: string | null;
  signal_percent: number | null;
  signal_dbm: number | null;
  channel: string | null;
  band: string | null;
  radio_type: string | null;
  auth: string | null;
  tx_rate_mbps: number | null;
  rx_rate_mbps: number | null;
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

interface UpdateInfo {
  current: string;
  latest: string;
  update_available: boolean;
  url: string;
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
let monitorSort: { key: "name" | "pid" | "connections" | "rx" | "tx"; dir: 1 | -1 } = {
  key: "connections",
  dir: -1,
};

// Historial mostrado actualmente (para filtro y CSV)
let historyBrowserLabel = "";
let historyEntries: BrowserEntry[] = [];

// Informe de diagnóstico acumulado (para exportar .txt)
const diagReportLines: string[] = [];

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
    let report = `OS: ${info.os}\n`;
    if (info.interfaces.length === 0) {
      box.append(cardRow("Sistema", info.os), cardRow("Estado", "Sin interfaces activas detectadas"));
      report += "Sin interfaces activas detectadas\n";
      diagAdd("Estado de la red", report);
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
      report += `${iface.name}: IP=${iface.ipv4.join("/")} GW=${iface.gateway.join("/") || "—"} DNS=${iface.dns.join("/") || "—"}${iface.mac ? ` MAC=${iface.mac}` : ""}\n`;
    }
    diagAdd("Estado de la red", report);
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

async function showWifiInfo() {
  const box = $("#wifi-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const w = await invoke<WifiInfo>("get_wifi_info");
    box.innerHTML = "";
    if (!w.connected) {
      box.append(cardRow("Estado", "Sin conexión Wi-Fi activa"));
      return;
    }
    box.append(cardRow("SSID", w.ssid ?? "—"));
    if (w.bssid) box.append(cardRow("BSSID", w.bssid));
    if (w.signal_percent != null) box.append(cardRow("Señal", `${w.signal_percent}%`));
    if (w.signal_dbm != null) box.append(cardRow("Señal", `${w.signal_dbm} dBm`));
    box.append(cardRow("Canal", [w.channel, w.band].filter(Boolean).join(" · ") || "—"));
    if (w.radio_type) box.append(cardRow("Radio", w.radio_type));
    if (w.auth) box.append(cardRow("Seguridad", w.auth));
    const rates = [w.rx_rate_mbps, w.tx_rate_mbps].filter((r) => r != null);
    if (rates.length > 0) box.append(cardRow("Velocidad", `${w.rx_rate_mbps ?? "?"} ↓ / ${w.tx_rate_mbps ?? "?"} ↑ Mbps`));
    diagAdd(`Wi-Fi ${w.ssid ?? ""}`, `Señal: ${w.signal_percent != null ? w.signal_percent + "%" : w.signal_dbm + " dBm"} · Canal: ${w.channel ?? "—"} · ${w.band ?? ""} · ${w.radio_type ?? ""} · ${w.auth ?? ""}`);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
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
    diagAdd(
      `Ping ${hostValue("#in-ping-host")}`,
      `Recibidos: ${received}/4${r.avg_ms != null ? ` · Latencia media: ${r.avg_ms.toFixed(1)} ms` : ""}`
    );
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
    diagAdd(`Ping ${hostValue("#in-ping-host")}`, `Error: ${e}`);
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

function sortedApps(): AppTraffic[] {
  const { key, dir } = monitorSort;
  return [...monitorApps].sort((a, b) => {
    const va = a[key];
    const vb = b[key];
    if (typeof va === "string" && typeof vb === "string") {
      return va.localeCompare(vb) * dir;
    }
    return ((va as number) - (vb as number)) * dir;
  });
}

function renderMonitor() {
  const body = $("#mon-body") as HTMLTableSectionElement;
  const totals = $("#mon-totals") as HTMLDivElement;

  // Marca la columna ordenada
  document.querySelectorAll<HTMLElement>("#mon-head-row th[data-sort]").forEach((th) => {
    const active = th.dataset.sort === monitorSort.key;
    th.classList.toggle("th-active", active);
    const arrow = active ? (monitorSort.dir === 1 ? " ▲" : " ▼") : "";
    if (!th.dataset.base) th.dataset.base = th.textContent ?? "";
    th.textContent = th.dataset.base + arrow;
  });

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
  for (const app of sortedApps()) {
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
    historyBrowserLabel = b.label;
    historyEntries = entries;
    (document.querySelector("#in-history-filter") as HTMLInputElement).value = "";
    (document.querySelector("#in-history-filter") as HTMLInputElement).disabled = entries.length === 0;
    (document.querySelector("#btn-history-csv") as HTMLButtonElement).disabled = entries.length === 0;
    renderHistoryList();
  } catch (e) {
    historyEntries = [];
    box.innerHTML = "";
    box.append(cardRow("Error", String(e)));
  }
}

function renderHistoryList() {
  const box = $("#history-out") as HTMLDivElement;
  box.innerHTML = "";

  if (historyEntries.length === 0) {
    if (historyBrowserLabel) {
      box.append(
        cardRow(historyBrowserLabel, "Sin entradas (o base bloqueada por el navegador abierto).")
      );
    }
    return;
  }

  const filter = ((document.querySelector("#in-history-filter") as HTMLInputElement)?.value ?? "")
    .toLowerCase()
    .trim();
  const visible = filter
    ? historyEntries.filter(
        (e) => e.url.toLowerCase().includes(filter) || e.title.toLowerCase().includes(filter)
      )
    : historyEntries;

  const h = document.createElement("div");
  h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
  h.textContent = `${historyBrowserLabel} — ${visible.length}${filter ? ` de ${historyEntries.length}` : ""} entradas`;
  box.append(h);

  for (const e of visible) {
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
}

function csvEscape(v: string): string {
  return `"${String(v).replace(/"/g, '""')}"`;
}

async function exportHistoryCsv() {
  if (historyEntries.length === 0) return;
  const lines = ["navegador,titulo,url,ultima_visita"];
  for (const e of historyEntries) {
    lines.push(
      [csvEscape(e.name), csvEscape(e.title), csvEscape(e.url), csvEscape(e.last_visit ?? "")].join(",")
    );
  }
  const slug = historyBrowserLabel.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  try {
    await invoke("save_export", {
      filename: `netfix_historial_${slug}.csv`,
      contents: lines.join("\r\n"),
    });
  } catch (err) {
    appendLog("error", String(err));
  }
}

// ────────────────────────── Exportar informe de diagnóstico ──────────────────────────

function diagAdd(section: string, body: string) {
  diagReportLines.push(`── ${section} ──`, body, "");
  (document.querySelector("#btn-export-diag") as HTMLButtonElement).disabled = false;
}

async function exportDiagReport() {
  const stamp2 = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
  const contents =
    `NetFix — Informe de diagnóstico\nGenerado: ${new Date().toLocaleString("es-ES")}\n\n` +
    diagReportLines.join("\n");
  try {
    await invoke("save_export", {
      filename: `netfix_diagnostico_${stamp2}.txt`,
      contents,
    });
  } catch (err) {
    appendLog("error", String(err));
  }
}

// ────────────────────────── Consola: copiar ──────────────────────────

async function copyConsole() {
  const text = logBox.innerText;
  if (!text.trim()) return;
  try {
    await navigator.clipboard.writeText(text);
    appendLog("info", "Consola copiada al portapapeles.");
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand("copy");
      appendLog("info", "Consola copiada al portapapeles.");
    } catch {
      appendLog("error", "No se pudo copiar la consola.");
    }
    ta.remove();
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

    // Chip de administrador (solo Windows): ETW y QoS mejoran con privilegios
    if (isWin) {
      const admin = await invoke<boolean>("is_admin");
      if (!admin) {
        ($("#btn-admin") as HTMLButtonElement).classList.remove("hidden");
      }
    }

    // Versión en el footer
    const ver = await invoke<string>("get_app_version");
    ($("#footer-version") as HTMLElement).textContent = `NetFix v${ver}`;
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

$("#btn-copy-log").addEventListener("click", () => void copyConsole());

// Diagnóstico
$("#btn-netinfo").addEventListener("click", () => void showNetInfo());
$("#btn-wifi").addEventListener("click", () => void showWifiInfo());
$("#btn-ping").addEventListener("click", () => void doPing());
$("#btn-trace").addEventListener("click", () => void doTrace());
$("#btn-nslookup").addEventListener("click", () => void doNslookup());
$("#btn-export-diag").addEventListener("click", () => void exportDiagReport());

// Monitor
$("#btn-mon-start").addEventListener("click", () => void startMonitor());
$("#btn-mon-stop").addEventListener("click", () => void stopMonitor());

// Orden de la tabla del monitor
document.querySelectorAll<HTMLTableCellElement>("#mon-head-row th[data-sort]").forEach((th) => {
  th.addEventListener("click", () => {
    const key = th.dataset.sort as typeof monitorSort.key;
    if (monitorSort.key === key) {
      monitorSort.dir = monitorSort.dir === 1 ? -1 : 1;
    } else {
      monitorSort = { key, dir: -1 };
    }
    renderMonitor();
  });
});

// Historial
$("#btn-dnscache").addEventListener("click", () => void showDnsCache());
$("#btn-dnscache-flush").addEventListener("click", () => void flushDnsCache());
$("#in-history-filter").addEventListener("input", renderHistoryList);
$("#btn-history-csv").addEventListener("click", () => void exportHistoryCsv());

// Prioridad
$("#btn-qos-apply").addEventListener("click", () => void applyQos());
$("#btn-qos-clear").addEventListener("click", () => void clearQos());

// Reiniciar como administrador (Windows)
$("#btn-admin").addEventListener("click", () => {
  void (async () => {
    try {
      await invoke("relaunch_as_admin");
    } catch (e) {
      appendLog("error", String(e));
    }
  })();
});

// Buscar actualizaciones (solo a petición del usuario)
$("#btn-check-updates").addEventListener("click", () => {
  void (async () => {
    appendLog("info", "Buscando actualizaciones en GitHub Releases…");
    try {
      const u = await invoke<UpdateInfo>("check_updates");
      if (u.update_available) {
        appendLog(
          "success",
          `Actualización disponible: ${u.latest} (tienes ${u.current}) — descarga en ${u.url}`
        );
      } else {
        appendLog("info", `Estás en la última versión (${u.current}).`);
      }
    } catch (e) {
      appendLog("error", String(e));
    }
  })();
});

// Atajos de teclado
const TAB_ORDER: TabId[] = ["actions", "diag", "monitor", "history", "qos"];
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
  const key = e.key.toLowerCase();
  if (e.shiftKey && key === "c") {
    e.preventDefault();
    void copyConsole();
    return;
  }
  if (e.shiftKey) return;
  if (key >= "1" && key <= "5") {
    e.preventDefault();
    switchTab(TAB_ORDER[Number(key) - 1]);
    return;
  }
  if (key === "l") {
    e.preventDefault();
    logBox.innerHTML = "";
    appendLog("info", "Consola limpiada.");
  }
});

// ────────────────────────── Recordar tamaño/posición de ventana ──────────────────────────

const WIN_KEY = "netfix_window";

function trackWindowState() {
  try {
    const win = getCurrentWindow();
    let timer: number | undefined;
    const scheduleSave = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        void (async () => {
          try {
            const size = await win.innerSize(); // físico
            const pos = await win.outerPosition(); // físico
            const dpr = window.devicePixelRatio || 1;
            localStorage.setItem(
              WIN_KEY,
              JSON.stringify({
                w: Math.round(size.width / dpr),
                h: Math.round(size.height / dpr),
                x: pos.x,
                y: pos.y,
              })
            );
          } catch {
            /* ignora */
          }
        })();
      }, 600);
    };
    void win.onResized(scheduleSave);
    void win.onMoved(scheduleSave);
  } catch {
    /* ignora */
  }
}

async function restoreWindowState() {
  try {
    const raw = localStorage.getItem(WIN_KEY);
    if (!raw) return;
    const s = JSON.parse(raw) as { w?: number; h?: number; x?: number; y?: number };
    const win = getCurrentWindow();
    if (s.w && s.h && s.w > 400 && s.h > 350) {
      await win.setSize(new LogicalSize(s.w, s.h));
    }
    if (typeof s.x === "number" && typeof s.y === "number") {
      // Evita ventanas perdidas fuera de pantalla en configuraciones multi-monitor cambiadas
      const clampedX = Math.min(Math.max(s.x, -100), 3000);
      const clampedY = Math.min(Math.max(s.y, -50), 2000);
      await win.setPosition(new LogicalPosition(clampedX, clampedY));
    }
  } catch {
    /* ignora */
  }
}

window.addEventListener("DOMContentLoaded", () => {
  void init();
  void restoreWindowState().then(trackWindowState);
});