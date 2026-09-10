/** Consola de logs: appendLog, filtro, colapso, copiar, limpiar. */
import { relativeTime } from "../utils/format";
import { getLang, t } from "../i18n";
import type { LogLevel } from "../types";
import { logBox, consoleCount, consoleWrapper, consoleHeader, consoleFilter, ui } from "./dom";

export const LOG_ICONS: Record<LogLevel, string> = {
  info: "ℹ",
  cmd: "▸",
  out: " ",
  success: "✓",
  error: "✗",
  warn: "⚠",
};

export const MAX_LOG_LINES = 500;

export function stamp(): string {
  return new Date().toLocaleTimeString("es-ES", { hour12: false });
}

export function appendLog(level: LogLevel, message: string): void {
  const line = document.createElement("div");
  line.className = `log-line log-${level}`;
  line.dataset.level = level;
  line.dataset.ts = String(Date.now());

  if (ui.logFilterText && !message.toLowerCase().includes(ui.logFilterText)) {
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
  ui.logCount++;

  // Virtual scrolling: limitar a MAX_LOG_LINES visibles
  while (logBox.children.length > MAX_LOG_LINES) {
    logBox.removeChild(logBox.firstChild!);
  }

  logBox.scrollTop = logBox.scrollHeight;

  // Actualizar contador
  if (consoleCount) consoleCount.textContent = String(ui.logCount);
}

export function clearConsole(): void {
  logBox.innerHTML = "";
  ui.logCount = 0;
  if (consoleCount) consoleCount.textContent = "0";
}

export function toggleConsole(): void {
  ui.consoleCollapsed = !ui.consoleCollapsed;
  consoleWrapper.classList.toggle("collapsed", ui.consoleCollapsed);
  consoleHeader.setAttribute("aria-expanded", String(!ui.consoleCollapsed));
}

export function filterConsole(): void {
  ui.logFilterText = consoleFilter.value.trim().toLowerCase();
  const lines = logBox.querySelectorAll<HTMLElement>(".log-line");
  lines.forEach((line) => {
    const msg = line.querySelector("span:last-child")?.textContent?.toLowerCase() ?? "";
    const matches = !ui.logFilterText || msg.includes(ui.logFilterText);
    line.classList.toggle("filtered-out", !matches);
  });
}

export async function copyConsole(): Promise<void> {
  const text = logBox.innerText;
  if (!text.trim()) return;
  try {
    await navigator.clipboard.writeText(text);
    appendLog("info", t("log.copy_ok"));
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand("copy");
      appendLog("info", t("log.copy_ok"));
    } catch {
      appendLog("error", t("log.copy_fail"));
    }
    ta.remove();
  }
}
