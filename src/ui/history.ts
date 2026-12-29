/** Historial: DNS cache, navegadores, lista filtrable, export CSV, borrado. */
import { invoke } from "@tauri-apps/api/core";
import { csvEscape } from "../utils/format";
import { t } from "../i18n";
import type { BrowserEntry, BrowserInfo, DnsEntry, Summary } from "../types";
import { $, ui } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { showProgress, hideProgress, setBtnBusy } from "./feedback";
import { cardRow, diagAdd, spinnerEl } from "./diag";
import { confirmDeleteHistory } from "./modal";

export async function showDnsCache(): Promise<void> {
  const box = $("#dnscache-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const entries = await invoke<DnsEntry[]>("get_dns_cache");
    box.innerHTML = "";
    if (entries.length === 0) {
      box.append(cardRow(t("row.cache"), t("row.cache_empty")));
      // Cache vacia tambien va al informe: tras un flush es el resultado
      // esperado del triage.
      diagAdd("Cache DNS", "Sin entradas\n");
      return;
    }
    for (const e of entries.slice(0, 100)) {
      box.append(cardRow(e.name, [e.record_type, e.value].filter(Boolean).join(" · ")));
    }
    if (entries.length > 100) box.append(cardRow("…", `${entries.length - 100} ${t("row.more_entries")}`));
    // Triagge de envenenamiento DNS: las entradas van al informe
    // exportable (primeras 20 + total) — es lo que soporte pide cuando un
    // dominio resuelve a IPs falsas. Las ultimas no van: el informe no
    // debe crecer sin techo; la card de la UI las muestra completas.
    const report = entries
      .slice(0, 20)
      .map((e) => `${e.name}: ${[e.record_type, e.value].filter(Boolean).join(" ")}`)
      .join("\n");
    const tail = entries.length > 20 ? `\n(+${entries.length - 20} mas en la card)\n` : "";
    diagAdd("Cache DNS", `${entries.length} entradas\n${report}\n${tail}`);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

export async function flushDnsCache(): Promise<void> {
  const btn = $("#btn-dnscache-flush") as HTMLButtonElement;
  setBtnBusy(btn, true);
  try {
    const s = await invoke<Summary>("clear_dns_cache");
    appendLog(s.ok ? "success" : "error", s.ok ? t("log.dns_flushed") : t("log.dns_flush_fail"));
    showToast(s.ok ? "success" : "error", s.ok ? t("toast.dns_flushed") : t("toast.action_err"));
  } catch (e) {
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

export async function loadBrowsers(): Promise<void> {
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

export async function showHistory(b: BrowserInfo): Promise<void> {
  const box = $("#history-out") as HTMLDivElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const entries = await invoke<BrowserEntry[]>("browser_history", { browserId: b.id });
    ui.historyBrowserLabel = b.label;
    ui.historyEntries = entries;
    (document.querySelector("#in-history-filter") as HTMLInputElement).value = "";
    (document.querySelector("#in-history-filter") as HTMLInputElement).disabled = entries.length === 0;
    (document.querySelector("#btn-history-csv") as HTMLButtonElement).disabled = entries.length === 0;
    renderHistoryList();
  } catch (e) {
    ui.historyEntries = [];
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  }
}

export function renderHistoryList(): void {
  const box = $("#history-out") as HTMLDivElement;
  box.innerHTML = "";

  if (ui.historyEntries.length === 0) {
    if (ui.historyBrowserLabel) {
      box.append(cardRow(ui.historyBrowserLabel, t("row.no_history")));
    }
    return;
  }

  const filter = ((document.querySelector("#in-history-filter") as HTMLInputElement)?.value ?? "")
    .toLowerCase().trim();
  const visible = filter
    ? ui.historyEntries.filter((e) => e.url.toLowerCase().includes(filter) || e.title.toLowerCase().includes(filter))
    : ui.historyEntries;

  const h = document.createElement("div");
  h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
  h.textContent = `${ui.historyBrowserLabel} — ${visible.length}${filter ? ` ${t("row.of")} ${ui.historyEntries.length}` : ""} ${t("row.entries")}`;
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

export async function exportHistoryCsv(): Promise<void> {
  if (ui.historyEntries.length === 0) return;
  const lines = ["navegador,titulo,url,ultima_visita"];
  for (const e of ui.historyEntries) {
    lines.push([csvEscape(e.name), csvEscape(e.title), csvEscape(e.url), csvEscape(e.last_visit ?? "")].join(","));
  }
  const slug = ui.historyBrowserLabel.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  try {
    await invoke("save_export", { filename: `netfix_historial_${slug}.csv`, contents: lines.join("\r\n") });
    showToast("success", t("toast.history_csv"));
  } catch (err) {
    appendLog("error", String(err));
    showToast("error", t("toast.action_err"));
  }
}
