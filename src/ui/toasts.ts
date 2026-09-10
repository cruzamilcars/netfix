/** Toasts flotantes con auto-dismiss. */
import { toastContainer, ui } from "./dom";

export type ToastLevel = "success" | "error" | "info" | "warn";

export function showToast(level: ToastLevel, message: string, durationMs = 4000): void {
  const toast = document.createElement("div");
  toast.className = `toast toast-${level}`;
  toast.setAttribute("role", "alert");

  const icon = document.createElement("span");
  icon.className = "toast-icon";
  icon.textContent = level === "success" ? "✓" : level === "error" ? "✗" : level === "warn" ? "⚠" : "ℹ";

  const msg = document.createElement("span");
  msg.className = "flex-1";
  msg.textContent = message;

  const close = document.createElement("button");
  close.className = "toast-close";
  close.innerHTML = '<svg class="h-3 w-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6 6 18M6 6l12 12"/></svg>';
  close.addEventListener("click", () => removeToast(toast));

  toast.append(icon, msg, close);
  toastContainer.appendChild(toast);
  ui.activeToastCount++;

  if (durationMs > 0) {
    setTimeout(() => removeToast(toast), durationMs);
  }
}

export function removeToast(toast: HTMLElement): void {
  if (toast.classList.contains("removing")) return;
  toast.classList.add("removing");
  ui.activeToastCount = Math.max(0, ui.activeToastCount - 1);
  setTimeout(() => toast.remove(), 300);
}
