import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize, LogicalPosition } from "@tauri-apps/api/dpi";
import "./styles.css";
import { createDedup, createTtlCache, debounce } from "./utils/async";
import { csvEscape, fmtBytes, fmtSpeed, relativeTime } from "./utils/format";
import { isLocalHost } from "./utils/net";
import { applyI18n, getLang, initLang, setLang, t, type I18nKey } from "./i18n";

// ─── Types (ver src/types.ts) ──────────────────────────────────────
import type {
  Action, AppTraffic, BrowserEntry, BrowserInfo, DnsEntry, LogEvent, LogLevel,
  NetworkInfo, OsInfo, PingResult, QosResult, Summary, TabId,
  TrafficSnapshot, UpdateInfo, WifiInfo, WifiPassword,
} from "./types";

// ─── Constants ───────────────────────────────────────────────────

const CONFIRM_KEY: Record<Action, I18nKey> = {
  renew_ip: "confirm.renew_ip",
  flush_dns: "confirm.flush_dns",
  deep_reset: "confirm.deep_reset",
};

const LOG_ICONS: Record<LogLevel, string> = {
  info: "ℹ",
  cmd: "▸",
  out: " ",
  success: "✓",
  error: "✗",
  warn: "⚠",
};

const TAB_ORDER: TabId[] = ["actions", "diag", "monitor", "history", "qos"];
const MAX_LOG_LINES = 500;
const CACHE_TTL_MS = 30_000;

// ─── DOM refs ────────────────────────────────────────────────────

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector(sel) as T;

const logBox = $("#console-body") as HTMLDivElement;
const statusBanner = $("#status-banner") as HTMLDivElement;
const osChip = $("#os-chip") as HTMLSpanElement;
const modal = $("#modal") as HTMLDivElement;
const modalTitle = $("#modal-title") as HTMLHeadingElement;
const modalText = $("#modal-text") as HTMLParagraphElement;
const modalOk = $("#modal-ok") as HTMLButtonElement;
const modalCancel = $("#modal-cancel") as HTMLButtonElement;
const progressBar = $("#progress-bar") as HTMLDivElement;
const toastContainer = $("#toast-container") as HTMLDivElement;
const consoleWrapper = $("#console-wrapper") as HTMLDivElement;
const consoleHeader = $("#console-header") as HTMLDivElement;
const consoleFilter = $("#console-filter") as HTMLInputElement;
const consoleCount = $("#console-count") as HTMLSpanElement;
const shortcutsOverlay = $("#shortcuts-overlay") as HTMLDivElement;

// ─── State ───────────────────────────────────────────────────────

let busy = false;
let pendingAction: Action | null = null;
let monitorRunning = false;
let monitorApps: AppTraffic[] = [];
let monitorTotals: { rx: number; tx: number } | null = null;
let monitorSpeed: { rx: number; tx: number } | null = null;
let lastSnap: { rx: number; tx: number; t: number } | null = null;
let monitorSort: { key: "name" | "pid" | "connections" | "rx" | "tx"; dir: 1 | -1 } = { key: "connections", dir: -1 };

let historyBrowserLabel = "";
let historyEntries: BrowserEntry[] = [];
const diagReportLines: string[] = [];

let offlineBannerDismissed = false;
let logCount = 0;
let consoleCollapsed = false;
let logFilterText = "";
let activeToastCount = 0;

// Cache para resultados de diagnóstico (ver src/utils/async.ts)
const diagCache = createTtlCache<unknown>(CACHE_TTL_MS);
const dedupCalls = createDedup();

// ─── Utilities (wrappers con la misma firma; impl. en src/utils/) ──

function getCached<T>(key: string): T | null {
  return diagCache.get(key) as T | null;
}

function setCache(key: string, data: unknown): void {
  diagCache.set(key, data);
}

async function deduped<T>(key: string, fn: () => Promise<T>): Promise<T> {
  return dedupCalls<T>(key, fn);
}

// ─── Toast system ────────────────────────────────────────────────

function showToast(level: "success" | "error" | "info" | "warn", message: string, durationMs = 4000): void {
  const toast = document.createElement("div");
  toast.className = `toast toast-${level}`;
  toast.setAttribute("role", "alert");

  const icon = document.createElement("span");
  icon.className = "toast-icon";
  icon.textContent = level === "success" ? "✓" : level === "error" ? "✗" : level === "warn" ? "⚠" : "ℹ";

  const msg = document.createElement("span");
  msg.className = "flex-1";
  msg.textContent = message;

  const close = document.createElement("button");
  close.className = "toast-close";
  close.innerHTML = '<svg class="h-3 w-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18M6 6l12 12"/></svg>';
  close.addEventListener("click", () => removeToast(toast));

  toast.append(icon, msg, close);
  toastContainer.appendChild(toast);
  activeToastCount++;

  if (durationMs > 0) {
    setTimeout(() => removeToast(toast), durationMs);
  }
}

function removeToast(toast: HTMLElement): void {
  if (toast.classList.contains("removing")) return;
  toast.classList.add("removing");
  activeToastCount = Math.max(0, activeToastCount - 1);
  setTimeout(() => toast.remove(), 300);
}

// ─── Progress bar ────────────────────────────────────────────────

function showProgress(): void {
  progressBar.classList.remove("hidden");
  progressBar.querySelector(".progress-bar-fill")!.classList.remove("determinate");
}

function hideProgress(): void {
  progressBar.classList.add("hidden");
}

// ─── Offline / sin conexión ──────────────────────────────────────
// isLocalHost vive en src/utils/net.ts (con tests).

function updateOfflineBanner(showLog = false): void {
  const banner = document.getElementById("offline-banner") as HTMLDivElement | null;
  if (!banner) return;
  const offline = !navigator.onLine;
  const dismissed = sessionStorage.getItem("offline-banner-dismissed") === "1" || offlineBannerDismissed;
  if (offline && !dismissed) {
    banner.classList.remove("hidden");
  } else {
    banner.classList.add("hidden");
  }

  document.querySelectorAll<HTMLElement>("[data-requires-net]").forEach((el) => {
    if (offline) {
      el.title = "Sin conexión a internet — solo funcionará con hosts locales (localhost, 127.0.0.1)";
      el.classList.add("opacity-70");
    } else {
      el.title = "";
      el.classList.remove("opacity-70");
    }
  });

  if (showLog) {
    if (offline) {
      appendLog("warn", "Sin conexión a internet detectada — las herramientas de reparación locales siguen disponibles. Ping/Traceroute/NSLookup y actualizaciones requieren internet.");
    } else {
      appendLog("info", "Conexión a internet restablecida.");
      sessionStorage.removeItem("offline-banner-dismissed");
      offlineBannerDismissed = false;
    }
  }
}

function dismissOfflineBanner(): void {
  offlineBannerDismissed = true;
  sessionStorage.setItem("offline-banner-dismissed", "1");
  const banner = document.getElementById("offline-banner") as HTMLDivElement | null;
  banner?.classList.add("hidden");
}

// ─── Log ─────────────────────────────────────────────────────────

function stamp(): string {
  return new Date().toLocaleTimeString("es-ES", { hour12: false });
}

function appendLog(level: LogLevel, message: string): void {
  const line = document.createElement("div");
  line.className = `log-line log-${level}`;
  line.dataset.level = level;
  line.dataset.ts = String(Date.now());

  if (logFilterText && !message.toLowerCase().includes(logFilterText)) {
    line.classList.add("filtered-out");
  }

  const ts = document.createElement("span");
  ts.className = "log-ts";
  ts.textContent = `[${relativeTime(Date.now(), getLang())}]`;
  ts.title = stamp();

  const icon = document.createElement("span");
  icon.className = "log-icon";
  icon.textContent = LOG_ICONS[level];

  const msg = document.createElement("span");
  msg.textContent = message;

  line.append(ts, icon, msg);
  logBox.appendChild(line);
  logCount++;

  // Virtual scrolling: limitar a MAX_LOG_LINES visibles
  while (logBox.children.length > MAX_LOG_LINES) {
    logBox.removeChild(logBox.firstChild!);
  }

  logBox.scrollTop = logBox.scrollHeight;

  // Actualizar contador
  if (consoleCount) consoleCount.textContent = String(logCount);
}

// ─── Console collapse ────────────────────────────────────────────

function toggleConsole(): void {
  consoleCollapsed = !consoleCollapsed;
  consoleWrapper.classList.toggle("collapsed", consoleCollapsed);
  consoleHeader.setAttribute("aria-expanded", String(!consoleCollapsed));
}

function filterConsole(): void {
  logFilterText = consoleFilter.value.trim().toLowerCase();
  const lines = logBox.querySelectorAll<HTMLElement>(".log-line");
  let visible = 0;
  lines.forEach((line) => {
    const msg = line.querySelector("span:last-child")?.textContent?.toLowerCase() ?? "";
    const matches = !logFilterText || msg.includes(logFilterText);
    line.classList.toggle("filtered-out", !matches);
    if (matches) visible++;
  });
}

// ─── Busy state ──────────────────────────────────────────────────

function setBusy(next: boolean): void {
  busy = next;
  document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
    btn.disabled = next;
    btn.classList.toggle("opacity-50", next);
    btn.classList.toggle("cursor-not-allowed", next);
    btn.classList.toggle("pointer-events-none", next);
  });
  if (next) showProgress(); else hideProgress();
}

// ─── Status banner ───────────────────────────────────────────────

function showBanner(state: "running" | "done", ok: boolean, extras?: string): void {
  statusBanner.classList.remove("hidden");
  statusBanner.classList.add("flex");
  statusBanner.innerHTML = "";

  if (state === "running") {
    const spinner = document.createElement("span");
    spinner.className = "spinner";
    const text = document.createElement("span");
    text.className = "text-slate-300";
    text.textContent = t("banner.running");
    statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-slate-700 bg-slate-900/70 px-4 py-3 text-sm";
    statusBanner.append(spinner, text);
  } else {
    statusBanner.classList.add("flex");
    if (ok) {
      statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-300";
    } else {
      statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-sm text-rose-300";
    }
    const dot = document.createElement("span");
    dot.className = `h-2 w-2 shrink-0 rounded-full ${ok ? "bg-emerald-400" : "bg-rose-400"}`;
    const text = document.createElement("span");
    text.textContent = extras ?? (ok ? t("banner.done_ok") : t("banner.done_err"));
    statusBanner.append(dot, text);
  }
}

// ─── Card status badges ──────────────────────────────────────────

function setCardStatus(btn: HTMLButtonElement, status: "running" | "success" | "error" | null): void {
  // Remover badge anterior
  const old = btn.querySelector(".card-badge");
  if (old) old.remove();
  btn.classList.remove("card-running", "card-success", "card-error");

  if (!status) return;

  btn.classList.add(`card-${status}`);
  const badge = document.createElement("span");
  badge.className = `card-badge card-badge-${status}`;
  badge.textContent = status === "running" ? "…" : status === "success" ? "✓" : "✗";
  btn.appendChild(badge);
}

// ─── Modal ───────────────────────────────────────────────────────

function askConfirm(action: Action): void {
  pendingAction = action;
  modalTitle.textContent = document.querySelector<HTMLSpanElement>(
    `button[data-action="${action}"] .action-title`
  )!.textContent!;
  modalText.textContent = t(CONFIRM_KEY[action]);
  modal.classList.add("show");
  modalOk.focus();
}

function closeModal(): void {
  modal.classList.remove("show");
  pendingAction = null;
}

function closeShortcuts(): void {
  shortcutsOverlay.classList.remove("show");
}

// ─── Run action ──────────────────────────────────────────────────

async function run(action: Action): Promise<void> {
  if (busy) return;
  setBusy(true);
  showBanner("running", false);
  appendLog("info", "────────────────────────────────────────");

  const cardBtn = $(`[data-action="${action}"]`) as HTMLButtonElement;
  setCardStatus(cardBtn, "running");

  try {
    const summary = await invoke<Summary>("net_action", { action });
    if (summary.ok) {
      showBanner("done", true, `Completado: ${summary.steps_ok} paso(s) OK en ${(summary.elapsed_ms / 1000).toFixed(1)} s.`);
      setCardStatus(cardBtn, "success");
      showToast("success", `${t("toast.action_ok")} (${(summary.elapsed_ms / 1000).toFixed(1)}s)`);
    } else {
      showBanner("done", false, `${summary.steps_ok} paso(s) OK, ${summary.steps_failed} con error. Revisa la consola.`);
      setCardStatus(cardBtn, "error");
      showToast("error", t("toast.action_err"));
    }
  } catch (e) {
    appendLog("error", `Error interno al invocar la operación: ${e}`);
    showBanner("done", false);
    setCardStatus(cardBtn, "error");
    showToast("error", `Error: ${e}`);
  } finally {
    setBusy(false);
    setTimeout(() => setCardStatus(cardBtn, null), 3000);
  }
}

// ─── Tabs (con animación) ────────────────────────────────────────

function switchTab(tab: TabId): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((btn) => {
    const isActive = btn.dataset.tab === tab;
    btn.classList.toggle("tab-active", isActive);
    btn.setAttribute("aria-selected", String(isActive));
  });
  document.querySelectorAll<HTMLElement>(".tab-panel").forEach((panel) => {
    const isTarget = panel.id === `tab-${tab}`;
    if (isTarget) {
      panel.classList.remove("hidden");
      panel.style.animation = "stagger-fade 0.25s ease-out";
    } else {
      panel.classList.add("hidden");
      panel.style.animation = "";
    }
  });
}

// ─── Diagnóstico ─────────────────────────────────────────────────

function cardRow(label: string, value: string): HTMLElement {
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

function spinnerEl(): HTMLElement {
  const s = document.createElement("span");
  s.className = "spinner";
  return s;
}

function setBtnBusy(btn: HTMLButtonElement, on: boolean): void {
  const label = btn.querySelector("[data-i18n]") ?? btn;
  if (on) {
    if (!btn.dataset.idle) btn.dataset.idle = label.textContent ?? "";
    label.textContent = t("btn.running");
    btn.disabled = true;
  } else {
    if (btn.dataset.idle) {
      label.textContent = btn.dataset.idle;
      delete btn.dataset.idle;
    }
    btn.disabled = false;
  }
}

function hostValue(id: string): string {
  const v = $(id) as HTMLInputElement;
  return v.value.trim();
}

async function showNetInfo(): Promise<void> {
  const box = $("#netinfo-out") as HTMLDivElement;

  // Check cache
  const cached = getCached<NetworkInfo>("netinfo");
  if (cached) {
    renderNetInfo(box, cached);
    showToast("info", t("toast.net_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const info = await deduped("netinfo", () => invoke<NetworkInfo>("get_network_info"));
    setCache("netinfo", info);
    renderNetInfo(box, info);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function renderNetInfo(box: HTMLDivElement, info: NetworkInfo): void {
  box.innerHTML = "";
  let report = `OS: ${info.os}\n`;
  if (info.interfaces.length === 0) {
    box.append(cardRow(t("row.system"), info.os), cardRow(t("row.status"), t("row.no_iface")));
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
}

async function showWifiInfo(): Promise<void> {
  const box = $("#wifi-out") as HTMLDivElement;

  const cached = getCached<WifiInfo>("wifi");
  if (cached) {
    renderWifiInfo(box, cached);
    showToast("info", t("toast.wifi_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const w = await deduped("wifi", () => invoke<WifiInfo>("get_wifi_info"));
    setCache("wifi", w);
    renderWifiInfo(box, w);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function renderWifiInfo(box: HTMLDivElement, w: WifiInfo): void {
  box.innerHTML = "";
  if (!w.connected) {
    box.append(cardRow(t("row.status"), t("row.no_wifi")));
    return;
  }
  box.append(cardRow(t("row.ssid"), w.ssid ?? "—"));
  if (w.bssid) box.append(cardRow("BSSID", w.bssid));
  if (w.signal_percent != null) box.append(cardRow(t("row.signal"), `${w.signal_percent}%`));
  if (w.signal_dbm != null) box.append(cardRow(t("row.signal"), `${w.signal_dbm} dBm`));
  box.append(cardRow(t("row.channel"), [w.channel, w.band].filter(Boolean).join(" · ") || "—"));
  if (w.radio_type) box.append(cardRow("Radio", w.radio_type));
  if (w.auth) box.append(cardRow(t("row.security"), w.auth));
  if (w.rx_rate_mbps != null || w.tx_rate_mbps != null) box.append(cardRow(t("row.speed"), `${w.rx_rate_mbps ?? "?"} ↓ / ${w.tx_rate_mbps ?? "?"} ↑ Mbps`));
  diagAdd(`Wi-Fi ${w.ssid ?? ""}`, `Señal: ${w.signal_percent != null ? w.signal_percent + "%" : w.signal_dbm + " dBm"} · Canal: ${w.channel ?? "—"} · ${w.band ?? ""} · ${w.radio_type ?? ""} · ${w.auth ?? ""}`);
}

async function showWifiPassword(): Promise<void> {
  const box = $("#wifi-password-out") as HTMLDivElement;
  const btn = $("#btn-wifi-pwd") as HTMLButtonElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  setBtnBusy(btn, true);
  try {
    const res = await invoke<WifiPassword>("get_wifi_password");
    box.innerHTML = "";
    box.append(cardRow(t("row.ssid"), res.ssid));
    if (res.password === null) {
      box.append(cardRow(t("row.password"), t("row.open")));
      appendLog("info", `Wi-Fi "${res.ssid}" es una red abierta (sin contraseña).`);
      return;
    }
    const row = document.createElement("div");
    row.className = "flex items-center gap-2 rounded-lg bg-slate-900/50 px-3 py-2 text-xs";
    const label = document.createElement("span");
    label.className = "shrink-0 text-slate-500";
    label.textContent = t("row.password");
    const pwdWrap = document.createElement("div");
    pwdWrap.className = "flex flex-1 items-center justify-end gap-2";
    const pwdEl = document.createElement("span");
    pwdEl.className = "break-all font-mono text-slate-200";
    pwdEl.textContent = "••••••••";
    let revealed = false;
    const toggle = document.createElement("button");
    toggle.className = "rounded border border-slate-700 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-800 transition";
    toggle.textContent = t("pwd.show");
    toggle.addEventListener("click", () => {
      revealed = !revealed;
      pwdEl.textContent = revealed ? (res.password as string) : "••••••••";
      toggle.textContent = revealed ? t("pwd.hide") : t("pwd.show");
      if (revealed) appendLog("warn", "Contraseña Wi-Fi revelada en pantalla — no la compartas en capturas.");
    });
    const copy = document.createElement("button");
    copy.className = "rounded bg-cyan-600 px-2 py-1 text-[11px] font-medium text-white hover:bg-cyan-500 transition";
    copy.textContent = t("btn.copy");
    copy.addEventListener("click", () => {
      void (async () => {
        const pwd = res.password as string;
        try {
          await navigator.clipboard.writeText(pwd);
          appendLog("success", `Contraseña de "${res.ssid}" copiada al portapapeles.`);
          showToast("success", t("toast.pwd_copied"));
          copy.textContent = t("pwd.copied");
          setTimeout(() => (copy.textContent = t("btn.copy")), 1500);
        } catch {
          const ta = document.createElement("textarea");
          ta.value = pwd;
          ta.style.position = "fixed";
          ta.style.opacity = "0";
          document.body.appendChild(ta);
          ta.select();
          try {
            document.execCommand("copy");
            appendLog("success", `Contraseña de "${res.ssid}" copiada.`);
            showToast("success", t("toast.pwd_copied"));
          } catch {
            appendLog("error", "No se pudo copiar la contraseña.");
            showToast("error", t("toast.copy_fail"));
          }
          ta.remove();
        }
      })();
    });
    pwdWrap.append(pwdEl, toggle, copy);
    row.append(label, pwdWrap);
    box.append(row);
    appendLog("success", `Contraseña de "${res.ssid}" obtenida (oculta por defecto).`);
  } catch (e) {
    box.innerHTML = "";
    const msg = String(e);
    box.append(cardRow(t("row.error"), msg));
    appendLog("error", msg);
  } finally {
    setBtnBusy(btn, false);
  }
}

const doPing = debounce(async function doPingInner(): Promise<void> {
  const btn = $("#btn-ping") as HTMLButtonElement;
  const box = $("#ping-out") as HTMLDivElement;
  const host = hostValue("#in-ping-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", `Sin conexión a internet — el ping a "${host}" requiere internet.`);
  }
  setBtnBusy(btn, true);
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const r = await invoke<PingResult>("ping_host", { host });
    box.innerHTML = "";
    const received = r.packets_received ?? 0;
    box.append(cardRow(t("row.received"), `${received} / 4`));
    if (r.avg_ms != null) box.append(cardRow(t("row.avg"), `${r.avg_ms.toFixed(1)} ms`));
    if (received === 0) {
      const noNet = !navigator.onLine && !isLocalHost(host);
      box.append(cardRow(t("row.status"), noNet ? t("row.no_reply_offline") : t("row.no_reply")));
    }
    diagAdd(`Ping ${host}`, `Recibidos: ${received}/4${r.avg_ms != null ? ` · Latencia media: ${r.avg_ms.toFixed(1)} ms` : ""}`);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    diagAdd(`Ping ${host}`, `Error: ${e}`);
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);

const doTrace = debounce(async function doTraceInner(): Promise<void> {
  const btn = $("#btn-trace") as HTMLButtonElement;
  const host = hostValue("#in-trace-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", `Sin conexión a internet — el traceroute a "${host}" requiere internet.`);
  }
  setBtnBusy(btn, true);
  try {
    await invoke("trace_route", { host });
    appendLog("success", "Traceroute finalizado.");
  } catch (e) {
    const msg = String(e);
    if (!navigator.onLine && !isLocalHost(host) && !msg.toLowerCase().includes("sin conexión")) {
      appendLog("warn", "Parece que no hay conexión. Las herramientas de reparación locales siguen disponibles.");
    }
    appendLog("error", msg);
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);

const doNslookup = debounce(async function doNslookupInner(): Promise<void> {
  const btn = $("#btn-nslookup") as HTMLButtonElement;
  const host = hostValue("#in-nslookup-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", `Sin conexión a internet — la consulta DNS de "${host}" requiere internet.`);
  }
  setBtnBusy(btn, true);
  try {
    await invoke("dns_lookup", { host });
  } catch (e) {
    appendLog("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);

// ─── Monitor ─────────────────────────────────────────────────────
// fmtBytes/fmtSpeed viven en src/utils/format.ts (con tests).

function sortedApps(): AppTraffic[] {
  const { key, dir } = monitorSort;
  return [...monitorApps].sort((a, b) => {
    const va = a[key];
    const vb = b[key];
    if (typeof va === "string" && typeof vb === "string") return va.localeCompare(vb) * dir;
    return ((va as number) - (vb as number)) * dir;
  });
}

function renderMonitor(): void {
  const body = $("#mon-body") as HTMLTableSectionElement;
  const totals = $("#mon-totals") as HTMLDivElement;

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
    const emptyMsg = monitorRunning ? t("monitor.sampling") : t("empty.monitor");
    body.innerHTML = `<tr><td colspan="7" class="px-3 py-6 text-center text-slate-500"><div class="empty-state"><span class="empty-state-icon" aria-hidden="true">📊</span><p class="empty-state-text"></p></div></td></tr>`;
    body.querySelector(".empty-state-text")!.textContent = emptyMsg;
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
    kill.textContent = t("btn.kill");
    kill.setAttribute("aria-label", `${t("btn.kill")} ${app.name} (PID ${app.pid})`);
    kill.addEventListener("click", () => {
      void (async () => {
        try {
          await invoke("kill_app", { pid: app.pid });
          appendLog("success", `Proceso ${app.name} (PID ${app.pid}) terminado.`);
          showToast("success", t("toast.proc_done"));
        } catch (e) {
          appendLog("error", String(e));
          showToast("error", String(e));
        }
      })();
    });
    tdKill.append(kill);
    tr.append(tdName, tdPid, tdConn, tdRemote, tdRx, tdTx, tdKill);
    body.appendChild(tr);
  }
}

async function startMonitor(): Promise<void> {
  const start = $("#btn-mon-start") as HTMLButtonElement;
  const stop = $("#btn-mon-stop") as HTMLButtonElement;
  try {
    await invoke("start_monitor");
    monitorRunning = true;
    start.disabled = true;
    stop.disabled = false;
    renderMonitor();
    showToast("info", t("toast.mon_started"));
  } catch (e) {
    appendLog("error", String(e));
  }
}

async function stopMonitor(): Promise<void> {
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
    showToast("info", t("toast.mon_stopped"));
  } catch (e) {
    appendLog("error", String(e));
  }
}

// ─── Historial ───────────────────────────────────────────────────

async function showDnsCache(): Promise<void> {
  const box = $("#dnscache-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const entries = await invoke<DnsEntry[]>("get_dns_cache");
    box.innerHTML = "";
    if (entries.length === 0) {
      box.append(cardRow(t("row.cache"), t("row.cache_empty")));
      return;
    }
    for (const e of entries.slice(0, 100)) {
      box.append(cardRow(e.name, [e.record_type, e.value].filter(Boolean).join(" · ")));
    }
    if (entries.length > 100) box.append(cardRow("…", `${entries.length - 100} ${t("row.more_entries")}`));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

async function flushDnsCache(): Promise<void> {
  const btn = $("#btn-dnscache-flush") as HTMLButtonElement;
  setBtnBusy(btn, true);
  try {
    const s = await invoke<Summary>("clear_dns_cache");
    appendLog(s.ok ? "success" : "error", s.ok ? "Caché DNS limpiada." : "Falló al limpiar la caché DNS.");
    showToast(s.ok ? "success" : "error", s.ok ? t("toast.dns_flushed") : t("toast.action_err"));
  } catch (e) {
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function loadBrowsers(): Promise<void> {
  const box = $("#browsers-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const browsers = await invoke<BrowserInfo[]>("get_browsers");
    box.innerHTML = "";
    if (browsers.length === 0) {
      box.append(cardRow(t("row.browsers"), t("row.none")));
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
      view.textContent = t("btn.view_history");
      view.addEventListener("click", () => void showHistory(b));
      const del = document.createElement("button");
      del.className = "btn-mini btn-mini-danger";
      del.textContent = t("btn.delete");
      del.addEventListener("click", () => void confirmDeleteHistory(b));
      actions.append(view, del);
      row.append(label, actions);
      box.append(row);
    }
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  }
}

async function showHistory(b: BrowserInfo): Promise<void> {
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
    box.append(cardRow(t("row.error"), String(e)));
  }
}

function renderHistoryList(): void {
  const box = $("#history-out") as HTMLDivElement;
  box.innerHTML = "";

  if (historyEntries.length === 0) {
    if (historyBrowserLabel) {
      box.append(cardRow(historyBrowserLabel, t("row.no_history")));
    }
    return;
  }

  const filter = ((document.querySelector("#in-history-filter") as HTMLInputElement)?.value ?? "")
    .toLowerCase().trim();
  const visible = filter
    ? historyEntries.filter((e) => e.url.toLowerCase().includes(filter) || e.title.toLowerCase().includes(filter))
    : historyEntries;

  const h = document.createElement("div");
  h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
  h.textContent = `${historyBrowserLabel} — ${visible.length}${filter ? ` ${t("row.of")} ${historyEntries.length}` : ""} ${t("row.entries")}`;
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

// csvEscape vive en src/utils/format.ts (con tests).

async function exportHistoryCsv(): Promise<void> {
  if (historyEntries.length === 0) return;
  const lines = ["navegador,titulo,url,ultima_visita"];
  for (const e of historyEntries) {
    lines.push([csvEscape(e.name), csvEscape(e.title), csvEscape(e.url), csvEscape(e.last_visit ?? "")].join(","));
  }
  const slug = historyBrowserLabel.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  try {
    await invoke("save_export", { filename: `netfix_historial_${slug}.csv`, contents: lines.join("\r\n") });
    showToast("success", t("toast.history_csv"));
  } catch (err) {
    appendLog("error", String(err));
    showToast("error", t("toast.action_err"));
  }
}

// ─── Exportar informe de diagnóstico ──────────────────────────────

function diagAdd(section: string, body: string): void {
  diagReportLines.push(`── ${section} ──`, body, "");
  (document.querySelector("#btn-export-diag") as HTMLButtonElement).disabled = false;
}

async function exportDiagReport(): Promise<void> {
  const stamp2 = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
  const contents = `NetFix — Informe de diagnóstico\nGenerado: ${new Date().toLocaleString("es-ES")}\n\n` + diagReportLines.join("\n");
  try {
    await invoke("save_export", { filename: `netfix_diagnostico_${stamp2}.txt`, contents });
    showToast("success", t("toast.diag_exported"));
  } catch (err) {
    appendLog("error", String(err));
  }
}

// ─── Consola: copiar ─────────────────────────────────────────────

async function copyConsole(): Promise<void> {
  const text = logBox.innerText;
  if (!text.trim()) return;
  try {
    await navigator.clipboard.writeText(text);
    appendLog("info", "Consola copiada al portapapeles.");
    showToast("info", t("toast.console_copied"));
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
      showToast("info", t("toast.console_copied"));
    } catch {
      appendLog("error", "No se pudo copiar la consola.");
      showToast("error", t("toast.copy_fail"));
    }
    ta.remove();
  }
}

async function confirmDeleteHistory(b: BrowserInfo): Promise<void> {
  pendingAction = null;
  modalTitle.textContent = `${t("delhist.title")} ${b.label}`;
  modalText.textContent = t("delhist.text");
  modal.classList.add("show");
  const ok = modalOk;
  ok.dataset.action = "delete_browser";
  ok.dataset.browser = b.id;
}

// ─── Prioridad (QoS) ─────────────────────────────────────────────

async function applyQos(): Promise<void> {
  const btn = $("#btn-qos-apply") as HTMLButtonElement;
  const box = $("#qos-out") as HTMLDivElement;
  const proc = hostValue("#in-qos-proc");
  if (!proc) {
    appendLog("error", "Indica el nombre del proceso primero.");
    showToast("warn", t("toast.need_proc"));
    return;
  }
  setBtnBusy(btn, true);
  try {
    const r = await invoke<QosResult>("apply_priority", { processName: proc });
    box.innerHTML = "";
    box.append(cardRow(t("row.priority"), r.message));
    showToast("success", t("toast.done_qos"));
    if (r.needs_restart) appendLog("info", "Reinicia la aplicación marcada para que el cambio surta efecto.");
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function clearQos(): Promise<void> {
  const btn = $("#btn-qos-clear") as HTMLButtonElement;
  const box = $("#qos-out") as HTMLDivElement;
  const proc = hostValue("#in-qos-proc");
  if (!proc) {
    appendLog("error", "Indica el nombre del proceso primero.");
    showToast("warn", t("toast.need_proc"));
    return;
  }
  setBtnBusy(btn, true);
  try {
    const r = await invoke<QosResult>("clear_priority", { processName: proc });
    box.innerHTML = "";
    box.append(cardRow(t("row.priority"), r.message));
    showToast("success", t("toast.cleared_qos"));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

// ─── Init ────────────────────────────────────────────────────────

function switchLang(): void {
  setLang(getLang() === "es" ? "en" : "es");
  applyI18n();
  // Las cabeceras ordenables cachean su texto base: invalidar y repintar.
  document.querySelectorAll<HTMLElement>("#mon-head-row th[data-sort]").forEach((th) => {
    delete th.dataset.base;
  });
  if (monitorRunning) renderMonitor();
}

async function init(): Promise<void> {
  initLang();
  applyI18n();
  updateOfflineBanner(false);
  window.addEventListener("online", () => updateOfflineBanner(true));
  window.addEventListener("offline", () => updateOfflineBanner(true));
  document.getElementById("btn-offline-dismiss")?.addEventListener("click", dismissOfflineBanner);

  if (!navigator.onLine) {
    setTimeout(() => updateOfflineBanner(true), 300);
  }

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
    if (isWin) {
      try {
        const admin = await invoke<boolean>("is_admin");
        if (!admin) ($("#btn-admin") as HTMLButtonElement).classList.remove("hidden");
      } catch { /* ignora */ }
    }
  } catch {
    osChip.textContent = t("os.unknown");
  }

  try {
    const ver = await invoke<string>("get_app_version");
    ($("#footer-version") as HTMLElement).textContent = `NetFix v${ver}`;
  } catch {
    ($("#footer-version") as HTMLElement).textContent = `NetFix`;
  }

  if (navigator.onLine) {
    appendLog("info", "NetFix listo. Selecciona una pestaña para comenzar.");
  } else {
    appendLog("info", "NetFix listo (modo sin conexión). Las acciones de reparación funcionan sin internet.");
  }
  void loadBrowsers().catch(() => appendLog("warn", "No se pudo cargar el historial de navegadores."));
  updateOfflineBanner(false);
}

// ─── Event listeners ─────────────────────────────────────────────

// Tabs (delegación: sobrevive a cualquier re-render de los botones)
const tabList = document.querySelector<HTMLElement>("[role='tablist']");
tabList?.addEventListener("click", (e) => {
  const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("[data-tab]");
  if (btn) switchTab(btn.dataset.tab as TabId);
});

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
        showToast("success", t("toast.history_deleted"));
      } catch (e) {
        appendLog("error", String(e));
        showToast("error", String(e));
      }
    })();
  }
});

modalCancel.addEventListener("click", closeModal);
modal.addEventListener("click", (e) => {
  if (e.target === modal) closeModal();
});

// Console
$("#btn-clear").addEventListener("click", () => {
  logBox.innerHTML = "";
  logCount = 0;
  if (consoleCount) consoleCount.textContent = "0";
});

$("#btn-copy-log").addEventListener("click", () => void copyConsole());

// Diagnóstico
$("#btn-netinfo").addEventListener("click", () => void showNetInfo());
$("#btn-wifi").addEventListener("click", () => void showWifiInfo());
$("#btn-wifi-pwd").addEventListener("click", () => void showWifiPassword());
$("#btn-ping").addEventListener("click", () => void doPing());
$("#btn-trace").addEventListener("click", () => void doTrace());
$("#btn-nslookup").addEventListener("click", () => void doNslookup());
$("#btn-export-diag").addEventListener("click", () => void exportDiagReport());

// Monitor
$("#btn-mon-start").addEventListener("click", () => void startMonitor());
$("#btn-mon-stop").addEventListener("click", () => void stopMonitor());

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

// Admin
$("#btn-admin").addEventListener("click", () => {
  void (async () => {
    try { await invoke("relaunch_as_admin"); } catch (e) { appendLog("error", String(e)); }
  })();
});

// Console collapse
consoleHeader.addEventListener("click", toggleConsole);
consoleHeader.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggleConsole(); }
});

// Console filter
consoleFilter.addEventListener("input", debounce(filterConsole, 150));

// Language toggle (ES/EN, persisted)
$("#btn-lang").addEventListener("click", switchLang);

// Shortcuts overlay
$("#btn-shortcuts-help").addEventListener("click", () => shortcutsOverlay.classList.add("show"));
$("#btn-shortcuts-close").addEventListener("click", closeShortcuts);
shortcutsOverlay.addEventListener("click", (e) => { if (e.target === shortcutsOverlay) closeShortcuts(); });

// Actualizaciones
$("#btn-check-updates").addEventListener("click", () => {
  void (async () => {
    if (!navigator.onLine) {
      appendLog("warn", "Sin conexión a internet — la búsqueda de actualizaciones requiere internet.");
      showToast("warn", t("toast.offline"));
      return;
    }
    appendLog("info", "Buscando actualizaciones en GitHub Releases…");
    showProgress();
    try {
      const u = await invoke<UpdateInfo>("check_updates");
      if (u.update_available) {
        appendLog("success", `Actualización disponible: ${u.latest} (tienes ${u.current}) — descarga en ${u.url}`);
        ($("#btn-download-update") as HTMLButtonElement).style.display = "inline";
        ($("#download-update-area") as HTMLElement).classList.remove("hidden");
        ($("#download-update-status") as HTMLElement).textContent = "";
        showToast("info", `${t("toast.update_avail")}: ${u.latest}`);
      } else {
        appendLog("info", `Estás en la última versión (${u.current}).`);
        showToast("info", `${t("toast.up_to_date")} (${u.current})`);
        ($("#btn-download-update") as HTMLButtonElement).style.display = "none";
        ($("#download-update-area") as HTMLElement).classList.add("hidden");
      }
    } catch (e) {
      const msg = String(e);
      if (!navigator.onLine && !msg.toLowerCase().includes("sin conexión")) {
        appendLog("warn", "Sin conexión a internet — no se pudo contactar con GitHub.");
      }
      appendLog("error", msg);
      showToast("error", msg);
    } finally {
      hideProgress();
    }
  })();
});

$("#btn-download-update").addEventListener("click", () => {
  void (async () => {
    if (!navigator.onLine) {
      appendLog("warn", "Sin conexión a internet — la descarga requiere internet.");
      showToast("warn", t("toast.offline"));
      return;
    }
    const statusEl = $("#download-update-status") as HTMLElement;
    const btn = $("#btn-download-update") as HTMLButtonElement;
    btn.disabled = true;
    // data-i18n span inside: update it if present so applyI18n stays consistent
    const btnLabel = btn.querySelector("[data-i18n]") ?? btn;
    if (!btn.dataset.idle) btn.dataset.idle = btnLabel.textContent ?? "";
    btnLabel.textContent = t("btn.downloading");
    statusEl.textContent = t("dl.status_bin");
    showProgress();
    try {
      const path = await invoke<string>("download_latest_release");
      statusEl.textContent = `${t("dl.done")} ${path}!`;
      appendLog("success", `Actualización descargada: ${path}`);
      showToast("success", t("toast.dl_ok"));
    } catch (e) {
      statusEl.textContent = `${t("row.error")}: ${e}`;
      appendLog("error", String(e));
      showToast("error", `${t("toast.dl_err")}: ${e}`);
    } finally {
      btn.disabled = false;
      if (btn.dataset.idle) {
        btnLabel.textContent = btn.dataset.idle;
        delete btn.dataset.idle;
      } else {
        btnLabel.textContent = t("btn.download_update");
      }
      hideProgress();
    }
  })();
});

// ─── Atajos de teclado ───────────────────────────────────────────

document.addEventListener("keydown", (e) => {
  // Escape: cerrar overlays
  if (e.key === "Escape") {
    if (shortcutsOverlay.classList.contains("show")) { closeShortcuts(); return; }
    if (modal.classList.contains("show")) { closeModal(); return; }
  }

  // F1: shortcuts
  if (e.key === "F1") {
    e.preventDefault();
    shortcutsOverlay.classList.toggle("show");
    return;
  }

  if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
  const key = e.key.toLowerCase();

  // Ctrl+Shift+C: copiar consola
  if (e.shiftKey && key === "c") {
    e.preventDefault();
    void copyConsole();
    return;
  }
  if (e.shiftKey) return;

  // Ctrl+1-5: cambiar tabs
  if (key >= "1" && key <= "5") {
    e.preventDefault();
    switchTab(TAB_ORDER[Number(key) - 1]);
    return;
  }

  // Ctrl+L: limpiar consola
  if (key === "l") {
    e.preventDefault();
    logBox.innerHTML = "";
    logCount = 0;
    if (consoleCount) consoleCount.textContent = "0";
    appendLog("info", "Consola limpiada.");
    return;
  }

  // Ctrl+`: colapsar consola
  if (key === "`") {
    e.preventDefault();
    toggleConsole();
  }
});

// ─── Recordar tamaño/posición de ventana ─────────────────────────

const WIN_KEY = "netfix_window";

function trackWindowState(): void {
  try {
    const win = getCurrentWindow();
    let timer: number | undefined;
    const scheduleSave = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        void (async () => {
          try {
            const size = await win.innerSize();
            const pos = await win.outerPosition();
            const dpr = window.devicePixelRatio || 1;
            localStorage.setItem(WIN_KEY, JSON.stringify({
              w: Math.round(size.width / dpr),
              h: Math.round(size.height / dpr),
              x: pos.x,
              y: pos.y,
            }));
          } catch { /* ignora */ }
        })();
      }, 600);
    };
    void win.onResized(scheduleSave);
    void win.onMoved(scheduleSave);
  } catch { /* ignora */ }
}

async function restoreWindowState(): Promise<void> {
  try {
    const raw = localStorage.getItem(WIN_KEY);
    if (!raw) return;
    const s = JSON.parse(raw) as { w?: number; h?: number; x?: number; y?: number };
    const win = getCurrentWindow();
    if (s.w && s.h && s.w > 400 && s.h > 350) {
      await win.setSize(new LogicalSize(s.w, s.h));
    }
    if (typeof s.x === "number" && typeof s.y === "number") {
      const clampedX = Math.min(Math.max(s.x, -100), 3000);
      const clampedY = Math.min(Math.max(s.y, -50), 2000);
      await win.setPosition(new LogicalPosition(clampedX, clampedY));
    }
  } catch { /* ignora */ }
}

window.addEventListener("DOMContentLoaded", () => {
  void init();
  void restoreWindowState().then(trackWindowState);
});
