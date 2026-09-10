/** Pestañas: cambio con delegación de eventos (inmune a re-renders). */
import type { TabId } from "../types";

export const TAB_ORDER: TabId[] = ["actions", "diag", "monitor", "history", "qos", "shield"];

export function switchTab(tab: TabId): void {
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
