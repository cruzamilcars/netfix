/** Ejecución de acciones de reparación (renew/flush/deep) con feedback completo. */
import { invoke } from "@tauri-apps/api/core";
import { t, tf } from "../i18n";
import type { Action, Summary } from "../types";
import { $, ui } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { setBusy, showBanner, setCardStatus } from "./feedback";

export async function run(action: Action): Promise<void> {
  if (ui.busy) return;
  setBusy(true);
  showBanner("running", false);
  appendLog("info", t("log.run_separator"));

  const cardBtn = $(`[data-action="${action}"]`) as HTMLButtonElement;
  setCardStatus(cardBtn, "running");

  try {
    const summary = await invoke<Summary>("net_action", { action });
    if (summary.ok) {
      showBanner("done", true, tf("log.done_steps", { steps: summary.steps_ok, secs: (summary.elapsed_ms / 1000).toFixed(1) }));
      setCardStatus(cardBtn, "success");
      showToast("success", `${t("toast.action_ok")} (${(summary.elapsed_ms / 1000).toFixed(1)}s)`);
    } else {
      showBanner("done", false, tf("log.done_partial", { ok: summary.steps_ok, failed: summary.steps_failed }));
      setCardStatus(cardBtn, "error");
      showToast("error", t("toast.action_err"));
    }
  } catch (e) {
    appendLog("error", tf("log.invoke_error", { err: String(e) }));
    showBanner("done", false);
    setCardStatus(cardBtn, "error");
    showToast("error", `Error: ${e}`);
  } finally {
    setBusy(false);
    setTimeout(() => setCardStatus(cardBtn, null), 3000);
  }
}
