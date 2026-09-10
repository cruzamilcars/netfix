/** Modal de confirmación + overlay de atajos. */
import { t, type I18nKey } from "../i18n";
import type { Action, BrowserInfo } from "../types";
import { modal, modalTitle, modalText, modalOk, shortcutsOverlay, ui } from "./dom";

export const CONFIRM_KEY: Record<Action, I18nKey> = {
  renew_ip: "confirm.renew_ip",
  flush_dns: "confirm.flush_dns",
  deep_reset: "confirm.deep_reset",
};

export function askConfirm(action: Action): void {
  ui.pendingAction = action;
  modalTitle.textContent = document.querySelector<HTMLSpanElement>(
    `button[data-action="${action}"] .action-title`
  )!.textContent!;
  modalText.textContent = t(CONFIRM_KEY[action]);
  modal.classList.add("show");
  modalOk.focus();
}

export function closeModal(): void {
  modal.classList.remove("show");
  ui.pendingAction = null;
}

export function closeShortcuts(): void {
  shortcutsOverlay.classList.remove("show");
}

/** Modal reutilizado para confirmar el borrado de historial de un navegador. */
export function confirmDeleteHistory(b: BrowserInfo): void {
  ui.pendingAction = null;
  modalTitle.textContent = `${t("delhist.title")} ${b.label}`;
  modalText.textContent = t("delhist.text");
  modal.classList.add("show");
  modalOk.dataset.action = "delete_browser";
  modalOk.dataset.browser = b.id;
}
