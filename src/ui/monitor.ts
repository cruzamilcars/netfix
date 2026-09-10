/** Monitor: tabla en vivo, orden, totales, start/stop. */
import { invoke } from "@tauri-apps/api/core";
import { fmtBytes, fmtSpeed } from "../utils/format";
import { t, tf } from "../i18n";
import type { AppTraffic } from "../types";
import { $, ui } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";

function sortedApps(): AppTraffic[] {
  const { key, dir } = ui.monitorSort;
  return [...ui.monitorApps].sort((a, b) => {
    const va = a[key];
    const vb = b[key];
    if (typeof va === "string" && typeof vb === "string") return va.localeCompare(vb) * dir;
    return ((va as number) - (vb as number)) * dir;
  });
}

export function renderMonitor(): void {
  const body = $("#mon-body") as HTMLTableSectionElement;
  const totals = $("#mon-totals") as HTMLDivElement;

  document.querySelectorAll<HTMLElement>("#mon-head-row th[data-sort]").forEach((th) => {
    const active = th.dataset.sort === ui.monitorSort.key;
    th.classList.toggle("th-active", active);
    const arrow = active ? (ui.monitorSort.dir === 1 ? " ▲" : " ▼") : "";
    if (!th.dataset.base) th.dataset.base = th.textContent ?? "";
    th.textContent = th.dataset.base + arrow;
  });

  totals.innerHTML = "";
  if (ui.monitorRunning && ui.monitorTotals) {
    const rx = document.createElement("span");
    rx.className = "rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-1 text-emerald-300";
    rx.textContent = `↓ Recibido: ${fmtBytes(ui.monitorTotals.rx)}${ui.monitorSpeed ? ` · ${fmtSpeed(ui.monitorSpeed.rx)}` : ""}`;
    const tx = document.createElement("span");
    tx.className = "rounded-lg border border-sky-500/30 bg-sky-500/10 px-3 py-1 text-sky-300";
    tx.textContent = `↑ Enviado: ${fmtBytes(ui.monitorTotals.tx)}${ui.monitorSpeed ? ` · ${fmtSpeed(ui.monitorSpeed.tx)}` : ""}`;
    totals.append(rx, tx);
  }

  if (!ui.monitorRunning || ui.monitorApps.length === 0) {
    const emptyMsg = ui.monitorRunning ? t("monitor.sampling") : t("empty.monitor");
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
          appendLog("success", tf("log.proc_killed", { name: app.name, pid: app.pid }));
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

export async function startMonitor(): Promise<void> {
  const start = $("#btn-mon-start") as HTMLButtonElement;
  const stop = $("#btn-mon-stop") as HTMLButtonElement;
  try {
    await invoke("start_monitor");
    ui.monitorRunning = true;
    start.disabled = true;
    stop.disabled = false;
    renderMonitor();
    showToast("info", t("toast.mon_started"));
  } catch (e) {
    appendLog("error", String(e));
  }
}

export async function stopMonitor(): Promise<void> {
  const start = $("#btn-mon-start") as HTMLButtonElement;
  const stop = $("#btn-mon-stop") as HTMLButtonElement;
  try {
    await invoke("stop_monitor");
    ui.monitorRunning = false;
    ui.monitorTotals = null;
    ui.monitorSpeed = null;
    ui.lastSnap = null;
    ui.monitorApps = [];
    start.disabled = false;
    stop.disabled = true;
    renderMonitor();
    showToast("info", t("toast.mon_stopped"));
  } catch (e) {
    appendLog("error", String(e));
  }
}
