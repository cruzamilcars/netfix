/** Feedback global: barra de progreso, banner de estado, badges de card, busy. */
import { t } from "../i18n";
import { statusBanner, progressBar, ui } from "./dom";

export function showProgress(): void {
  progressBar.classList.remove("hidden");
  progressBar.querySelector(".progress-bar-fill")!.classList.remove("determinate");
}

export function hideProgress(): void {
  progressBar.classList.add("hidden");
}

export function setBusy(next: boolean): void {
  ui.busy = next;
  document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
    btn.disabled = next;
    btn.classList.toggle("opacity-50", next);
    btn.classList.toggle("cursor-not-allowed", next);
    btn.classList.toggle("pointer-events-none", next);
  });
  if (next) showProgress(); else hideProgress();
}

export function showBanner(state: "running" | "done", ok: boolean, extras?: string): void {
  statusBanner.classList.remove("hidden");
  statusBanner.classList.add("flex");
  statusBanner.innerHTML = "";

  if (state === "running") {
    const spinner = document.createElement("span");
    spinner.className = "spinner";
    const text = document.createElement("span");
    text.className = "text-slate-300";
    text.textContent = t("banner.running");
    statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-slate-700 bg-slate-900/70 px-4 py-3 text-sm";
    statusBanner.append(spinner, text);
  } else {
    statusBanner.classList.add("flex");
    if (ok) {
      statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-300";
    } else {
      statusBanner.className = "mt-5 hidden items-center gap-3 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-sm text-rose-300";
    }
    const dot = document.createElement("span");
    dot.className = `h-2 w-2 shrink-0 rounded-full ${ok ? "bg-emerald-400" : "bg-rose-400"}`;
    const text = document.createElement("span");
    text.textContent = extras ?? (ok ? t("banner.done_ok") : t("banner.done_err"));
    statusBanner.append(dot, text);
  }
}

export function setCardStatus(btn: HTMLButtonElement, status: "running" | "success" | "error" | null): void {
  // Remover badge anterior
  const old = btn.querySelector(".card-badge");
  if (old) old.remove();
  btn.classList.remove("card-running", "card-success", "card-error");

  if (!status) return;

  btn.classList.add(`card-${status}`);
  const badge = document.createElement("span");
  badge.className = `card-badge card-badge-${status}`;
  badge.textContent = status === "running" ? "…" : status === "success" ? "✓" : "✗";
  btn.appendChild(badge);
}

export function setBtnBusy(btn: HTMLButtonElement, on: boolean): void {
  const label = btn.querySelector("[data-i18n]") ?? btn;
  if (on) {
    if (!btn.dataset.idle) btn.dataset.idle = label.textContent ?? "";
    label.textContent = t("btn.running");
    btn.disabled = true;
  } else {
    if (btn.dataset.idle) {
      label.textContent = btn.dataset.idle;
      delete btn.dataset.idle;
    }
    btn.disabled = false;
  }
}
