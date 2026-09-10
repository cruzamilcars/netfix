/** QoS: aplicar/limpiar prioridad por proceso. */
import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import type { QosResult } from "../types";
import { $ } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { setBtnBusy } from "./feedback";
import { cardRow, hostValue } from "./diag";

async function qosInvoke(cmd: "apply_priority" | "clear_priority", btnId: string): Promise<void> {
  const btn = $(btnId) as HTMLButtonElement;
  const box = $("#qos-out") as HTMLDivElement;
  const proc = hostValue("#in-qos-proc");
  if (!proc) {
    appendLog("error", t("log.needs_proc"));
    showToast("warn", t("toast.need_proc"));
    return;
  }
  setBtnBusy(btn, true);
  try {
    const r = await invoke<QosResult>(cmd, { processName: proc });
    box.innerHTML = "";
    box.append(cardRow(t("row.priority"), r.message));
    if (cmd === "apply_priority" && r.needs_restart) {
      appendLog("info", t("log.qos_restart"));
    }
    showToast("success", cmd === "apply_priority" ? t("toast.done_qos") : t("toast.cleared_qos"));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

export async function applyQos(): Promise<void> {
  await qosInvoke("apply_priority", "#btn-qos-apply");
}

export async function clearQos(): Promise<void> {
  await qosInvoke("clear_priority", "#btn-qos-clear");
}
