/** Actualizaciones: check + descarga del instalador. */
import { invoke } from "@tauri-apps/api/core";
import { t, tf } from "../i18n";
import type { UpdateInfo } from "../types";
import { $ } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { showProgress, hideProgress } from "./feedback";

export async function checkUpdates(): Promise<void> {
  if (!navigator.onLine) {
    appendLog("warn", tf("log.needs_net", { what: t("log.needs_net_check") }));
    showToast("warn", t("toast.offline"));
    return;
  }
  appendLog("info", t("log.updates_searching"));
  showProgress();
  try {
    const u = await invoke<UpdateInfo>("check_updates");
    if (u.update_available) {
      appendLog("success", tf("log.update_avail", { latest: u.latest, current: u.current, url: u.url }));
      ($("#btn-download-update") as HTMLButtonElement).style.display = "inline";
      ($("#download-update-area") as HTMLElement).classList.remove("hidden");
      ($("#download-update-status") as HTMLElement).textContent = "";
      showToast("info", `${t("toast.update_avail")}: ${u.latest}`);
    } else if (u.dev_build_ahead) {
      // Build de desarrollo mas nueva que la ultima release publicada (CI
      // deshabilitado o release sin publicar): NO es "todo al dia" - el
      // mensaje anterior confundia exactamente este caso.
      appendLog("warn", tf("log.dev_build_ahead", { current: u.current, latest: u.latest }));
      showToast("warn", t("toast.dev_build_ahead"));
      ($("#btn-download-update") as HTMLButtonElement).style.display = "none";
      ($("#download-update-area") as HTMLElement).classList.add("hidden");
    } else {
      appendLog("info", tf("log.up_to_date", { current: u.current }));
      showToast("info", `${t("toast.up_to_date")} (${u.current})`);
      ($("#btn-download-update") as HTMLButtonElement).style.display = "none";
      ($("#download-update-area") as HTMLElement).classList.add("hidden");
    }
  } catch (e) {
    const msg = String(e);
    if (!navigator.onLine && !msg.toLowerCase().includes("sin conexión")) {
      appendLog("warn", t("log.gh_unreachable"));
    }
    appendLog("error", msg);
    showToast("error", msg);
  } finally {
    hideProgress();
  }
}

export async function downloadUpdate(): Promise<void> {
  if (!navigator.onLine) {
    appendLog("warn", tf("log.needs_net", { what: t("log.needs_net_dl") }));
    showToast("warn", t("toast.offline"));
    return;
  }
  const statusEl = $("#download-update-status") as HTMLElement;
  const btn = $("#btn-download-update") as HTMLButtonElement;
  btn.disabled = true;
  const btnLabel = btn.querySelector("[data-i18n]") ?? btn;
  if (!btn.dataset.idle) btn.dataset.idle = btnLabel.textContent ?? "";
  btnLabel.textContent = t("btn.downloading");
  statusEl.textContent = t("dl.status_bin");
  showProgress();
  try {
    const path = await invoke<string>("download_latest_release");
    statusEl.textContent = `${t("dl.done")} ${path}!`;
    appendLog("success", tf("log.dl_ok", { path }));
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
}
