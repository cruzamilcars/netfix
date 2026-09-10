/** Offline banner + estado de ventana (tamaño/posición persistidos). */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize, LogicalPosition } from "@tauri-apps/api/dpi";
import { t } from "../i18n";
import type { TabId } from "../types";
import { ui, modal } from "./dom";
import { appendLog } from "./console";
import { closeModal } from "./modal";

// ─── Offline / sin conexión ──────────────────────────────────────

export function updateOfflineBanner(showLog = false): void {
  const banner = document.getElementById("offline-banner") as HTMLDivElement | null;
  if (!banner) return;
  const offline = !navigator.onLine;
  const dismissed = sessionStorage.getItem("offline-banner-dismissed") === "1" || ui.offlineBannerDismissed;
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
      appendLog("warn", t("log.offline_detected"));
    } else {
      appendLog("info", t("log.online_restored"));
      sessionStorage.removeItem("offline-banner-dismissed");
      ui.offlineBannerDismissed = false;
    }
  }
}

export function dismissOfflineBanner(): void {
  ui.offlineBannerDismissed = true;
  sessionStorage.setItem("offline-banner-dismissed", "1");
  const banner = document.getElementById("offline-banner") as HTMLDivElement | null;
  banner?.classList.add("hidden");
}

// ─── Recordar tamaño/posición de ventana ─────────────────────────

const WIN_KEY = "netfix_window";

export function trackWindowState(): void {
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

export async function restoreWindowState(): Promise<void> {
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

/** Escape/F1 + atajos globales de teclado. */
export function bindGlobalShortcuts(
  onSwitchTab: (tab: TabId) => void,
  onCopyConsole: () => void,
  onToggleConsole: () => void,
  onClearConsole: () => void,
  onCloseShortcuts: () => void,
  switchTabOrder: readonly TabId[],
): void {
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (document.getElementById("shortcuts-overlay")?.classList.contains("show")) { onCloseShortcuts(); return; }
      if (modal.classList.contains("show")) { closeModal(); return; }
    }

    if (e.key === "F1") {
      e.preventDefault();
      document.getElementById("shortcuts-overlay")?.classList.toggle("show");
      return;
    }

    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const key = e.key.toLowerCase();

    if (e.shiftKey && key === "c") {
      e.preventDefault();
      onCopyConsole();
      return;
    }
    if (e.shiftKey) return;

    if (key >= "1" && key <= "5") {
      e.preventDefault();
      onSwitchTab(switchTabOrder[Number(key) - 1]);
      return;
    }

    if (key === "l") {
      e.preventDefault();
      onClearConsole();
      appendLog("info", t("log.console_cleared"));
      return;
    }

    if (key === "`") {
      e.preventDefault();
      onToggleConsole();
    }
  });
}
