/** Orquestador: init, event listeners y atajos. La lógica vive en src/ui/*.
 *  El módulo se carga con el DOM ya presente (script defer + test DOMContentLoaded).
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";
import { debounce } from "./utils/async";
import { applyI18n, getLang, initLang, setLang, t } from "./i18n";
import type { LogEvent, OsInfo, TabId, TrafficSnapshot } from "./types";

import {
  $, osChip, modal, modalOk, modalCancel,
  shortcutsOverlay, consoleHeader, consoleFilter, ui,
} from "./ui/dom";
import { appendLog, clearConsole, toggleConsole, filterConsole, copyConsole } from "./ui/console";
import { showToast } from "./ui/toasts";
import { TAB_ORDER, switchTab } from "./ui/tabs";
import { askConfirm, closeModal, closeShortcuts } from "./ui/modal";
import { run } from "./ui/actions";
import {
  doPing, doPingMonitor, doTrace, doNslookup, connectToSavedNetwork, exportDiagReport, runBufferbloat, runSpeedTest, sendWol, showArpWatch, showBatteryHealth, showDiskHealth, showHostsAudit, showNetInfo, showSavedWifiNetworks, showSecurityPosture, showSpoolerStatus, showStartupItems, showSystemUptime, showWifiInfo, showWifiPassword, showWifiScan,
} from "./ui/diag";
import { renderMonitor, startMonitor, stopMonitor } from "./ui/monitor";
import { flushDnsCache, loadBrowsers, renderHistoryList, exportHistoryCsv, showDnsCache } from "./ui/history";
import { applyQos, clearQos } from "./ui/qos";
import { checkUpdates, downloadUpdate } from "./ui/updates";
import { scanDevices, checkRouterStatus, listUpnpMappings, initShield, showCurrentDns } from "./ui/shield";
import {
  updateOfflineBanner, dismissOfflineBanner, trackWindowState, restoreWindowState, bindGlobalShortcuts,
} from "./ui/window";

// ─── Init ────────────────────────────────────────────────────────

function switchLang(): void {
  setLang(getLang() === "es" ? "en" : "es");
  applyI18n();
  ui.lang = getLang();
  void invoke("set_lang", { lang: getLang() });
  // Las cabeceras ordenables cachean su texto base: invalidar y repintar.
  document.querySelectorAll<HTMLElement>("#mon-head-row th[data-sort]").forEach((th) => {
    delete th.dataset.base;
  });
  if (ui.monitorRunning) renderMonitor();
}

async function init(): Promise<void> {
  initLang();
  applyI18n();
  ui.lang = getLang();
  void invoke("set_lang", { lang: getLang() });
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
    ui.monitorApps = snap.apps;
    if (ui.lastSnap && snap.timestamp_ms > ui.lastSnap.t) {
      const dt = (snap.timestamp_ms - ui.lastSnap.t) / 1000;
      ui.monitorSpeed = {
        rx: Math.max(0, (snap.total_rx - ui.lastSnap.rx) / dt),
        tx: Math.max(0, (snap.total_tx - ui.lastSnap.tx) / dt),
      };
    }
    ui.lastSnap = { rx: snap.total_rx, tx: snap.total_tx, t: snap.timestamp_ms };
    ui.monitorTotals = { rx: snap.total_rx, tx: snap.total_tx };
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
    appendLog("info", t("log.ready"));
  } else {
    appendLog("info", t("log.ready_offline"));
  }
  void loadBrowsers().catch(() => appendLog("warn", t("log.browsers_fail")));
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
  btn.addEventListener("click", () => askConfirm(btn.dataset.action as import("./types").Action));
});

modalOk.addEventListener("click", () => {
  const action = ui.pendingAction;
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
        appendLog("success", t("log.history_deleted"));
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

// Consola
$("#btn-clear").addEventListener("click", clearConsole);
$("#btn-copy-log").addEventListener("click", () => void copyConsole());

// Diagnóstico
$("#btn-netinfo").addEventListener("click", () => void showNetInfo());
$("#btn-wifi").addEventListener("click", () => void showWifiInfo());
$("#btn-wifi-scan").addEventListener("click", () => void showWifiScan());
$("#btn-wifi-pwd").addEventListener("click", () => void showWifiPassword());
$("#btn-ping").addEventListener("click", () => void doPing());
$("#btn-ping-monitor").addEventListener("click", () => void doPingMonitor());
$("#btn-trace").addEventListener("click", () => void doTrace());
$("#btn-nslookup").addEventListener("click", () => void doNslookup());
$("#btn-disk").addEventListener("click", () => void showDiskHealth());
$("#btn-battery").addEventListener("click", () => void showBatteryHealth());
$("#btn-startup").addEventListener("click", () => void showStartupItems());
$("#btn-posture").addEventListener("click", () => void showSecurityPosture());
$("#btn-uptime").addEventListener("click", () => void showSystemUptime());
$("#btn-hosts").addEventListener("click", () => void showHostsAudit());
$("#btn-arp").addEventListener("click", () => void showArpWatch());
$("#btn-wol").addEventListener("click", () => void sendWol());
  $("#btn-saved-connect").addEventListener("click", () => void connectToSavedNetwork());
$("#btn-spooler").addEventListener("click", () => void showSpoolerStatus());
$("#btn-savedwifi").addEventListener("click", () => void showSavedWifiNetworks());
$("#btn-speed").addEventListener("click", () => void runSpeedTest());
$("#btn-bufferbloat").addEventListener("click", () => void runBufferbloat());
$("#btn-export-diag").addEventListener("click", () => void exportDiagReport());

// Monitor
$("#btn-mon-start").addEventListener("click", () => void startMonitor());
$("#btn-mon-stop").addEventListener("click", () => void stopMonitor());

document.querySelectorAll<HTMLTableCellElement>("#mon-head-row th[data-sort]").forEach((th) => {
  th.addEventListener("click", () => {
    const key = th.dataset.sort as typeof ui.monitorSort.key;
    if (ui.monitorSort.key === key) {
      ui.monitorSort.dir = ui.monitorSort.dir === 1 ? -1 : 1;
    } else {
      ui.monitorSort = { key, dir: -1 };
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

// Escudo
$("#btn-scan-devices").addEventListener("click", () => void scanDevices());
$("#btn-router-status").addEventListener("click", () => void checkRouterStatus());
$("#btn-dns-effective").addEventListener("click", () => void showCurrentDns());
$("#btn-upnp-list").addEventListener("click", () => void listUpnpMappings());
void initShield();

// Admin
$("#btn-admin").addEventListener("click", () => {
  void (async () => {
    try { await invoke("relaunch_as_admin"); } catch (e) { appendLog("error", String(e)); }
  })();
});

// Consola: colapso y filtro
consoleHeader.addEventListener("click", toggleConsole);
consoleHeader.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") { e.preventDefault(); toggleConsole(); }
});
consoleFilter.addEventListener("input", debounce(filterConsole, 150));

// Idioma
$("#btn-lang").addEventListener("click", switchLang);

// Atajos overlay
$("#btn-shortcuts-help").addEventListener("click", () => shortcutsOverlay.classList.add("show"));
$("#btn-shortcuts-close").addEventListener("click", closeShortcuts);
shortcutsOverlay.addEventListener("click", (e) => { if (e.target === shortcutsOverlay) closeShortcuts(); });

// Actualizaciones
$("#btn-check-updates").addEventListener("click", () => void checkUpdates());
$("#btn-download-update").addEventListener("click", () => void downloadUpdate());

// Atajos globales
bindGlobalShortcuts(switchTab, () => void copyConsole(), toggleConsole, clearConsole, closeShortcuts, TAB_ORDER);

window.addEventListener("DOMContentLoaded", () => {
  void init();
  void restoreWindowState().then(trackWindowState);
});
