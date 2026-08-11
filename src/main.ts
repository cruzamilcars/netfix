import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./styles.css";

type Action = "renew_ip" | "flush_dns" | "deep_reset";
type LogLevel = "info" | "cmd" | "out" | "success" | "error" | "warn";

interface Summary {
  action: string;
  ok: boolean;
  steps_ok: number;
  steps_failed: number;
  elapsed_ms: number;
}

interface LogEvent {
  level: LogLevel;
  message: string;
}

interface OsInfo {
  name: string;
  detail: string;
}

const CONFIRM_TEXT: Record<Action, string> = {
  renew_ip:
    "Se liberará tu dirección IP actual y se solicitará una nueva. Tu conexión se interrumpirá unos segundos. Además, el sistema pedirá permisos de administrador.",
  flush_dns:
    "Se vaciará la caché DNS del sistema. El comando podrá pedir permisos de administrador.",
  deep_reset:
    "Se restablecerá la pila de red por completo (Winsock, TCP/IP, DNS, interfaces). Perderás la conexión temporalmente y puede requerirse reiniciar el equipo. ¿Continuar?",
};

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector(sel) as T;

const logBox = $("#log") as HTMLDivElement;
const statusBanner = $("#status-banner") as HTMLDivElement;
const osChip = $("#os-chip") as HTMLSpanElement;
const modal = $("#modal") as HTMLDivElement;
const modalTitle = $("#modal-title") as HTMLHeadingElement;
const modalText = $("#modal-text") as HTMLParagraphElement;
const modalOk = $("#modal-ok") as HTMLButtonElement;
const modalCancel = $("#modal-cancel") as HTMLButtonElement;

let busy = false;
let pendingAction: Action | null = null;

function stamp(): string {
  return new Date().toLocaleTimeString("es-ES", { hour12: false });
}

function appendLog(level: LogLevel, message: string) {
  const line = document.createElement("div");
  line.className = `log-line log-${level}`;

  const ts = document.createElement("span");
  ts.className = "log-ts";
  ts.textContent = `[${stamp()}]`;

  const msg = document.createElement("span");
  msg.textContent = message;

  line.append(ts, msg);
  logBox.appendChild(line);
  logBox.scrollTop = logBox.scrollHeight;
}

function setBusy(next: boolean) {
  busy = next;
  document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
    btn.disabled = next;
    btn.classList.toggle("opacity-50", next);
    btn.classList.toggle("cursor-not-allowed", next);
    btn.classList.toggle("pointer-events-none", next);
  });
}

function showBanner(state: "running" | "done", ok: boolean, extras?: string) {
  statusBanner.classList.remove("hidden");
  statusBanner.classList.add("flex");
  statusBanner.innerHTML = "";

  if (state === "running") {
    const spinner = document.createElement("span");
    spinner.className = "h-4 w-4 shrink-0 animate-spin rounded-full border-2 border-slate-500 border-t-emerald-400";
    const text = document.createElement("span");
    text.className = "text-slate-300";
    text.textContent = "Ejecutando operación… Se solicitarán permisos de administrador si es necesario.";
    statusBanner.className =
      "mt-5 hidden items-center gap-3 rounded-xl border border-slate-700 bg-slate-900/70 px-4 py-3 text-sm";
    statusBanner.append(spinner, text);
  } else {
    statusBanner.classList.add("flex");
    if (ok) {
      statusBanner.className =
        "mt-5 hidden items-center gap-3 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-sm text-emerald-300";
    } else {
      statusBanner.className =
        "mt-5 hidden items-center gap-3 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-sm text-rose-300";
    }
    const dot = document.createElement("span");
    dot.className = `h-2 w-2 shrink-0 rounded-full ${ok ? "bg-emerald-400" : "bg-rose-400"}`;
    const text = document.createElement("span");
    text.textContent = extras ?? (ok ? "Operación completada con éxito." : "La operación terminó con errores. Revisa la consola.");
    statusBanner.append(dot, text);
  }
}

function askConfirm(action: Action) {
  pendingAction = action;
  modalTitle.textContent = document.querySelector<HTMLSpanElement>(
    `button[data-action="${action}"] .action-title`
  )!.textContent!;
  modalText.textContent = CONFIRM_TEXT[action];
  modal.classList.add("show");
}

function closeModal() {
  modal.classList.remove("show");
  pendingAction = null;
}

async function run(action: Action) {
  if (busy) return;
  setBusy(true);
  showBanner("running", false);
  appendLog("info", "────────────────────────────────────────");

  try {
    const summary = await invoke<Summary>("net_action", { action });
    if (summary.ok) {
      showBanner(
        "done",
        true,
        `Completado: ${summary.steps_ok} paso(s) OK en ${(summary.elapsed_ms / 1000).toFixed(1)} s.`
      );
    } else {
      showBanner(
        "done",
        false,
        `${summary.steps_ok} paso(s) OK, ${summary.steps_failed} con error. Revisa la consola.`
      );
    }
  } catch (e) {
    appendLog("error", `Error interno al invocar la operación: ${e}`);
    showBanner("done", false);
  } finally {
    setBusy(false);
  }
}

async function init() {
  await listen<LogEvent>("log", (event) => {
    appendLog(event.payload.level, event.payload.message);
  });

  try {
    const info = await invoke<OsInfo>("get_os_info");
    osChip.textContent = `${info.name} · ${info.detail}`;
    const isWin = info.name === "Windows";
    osChip.classList.toggle("border-emerald-500/40", isWin);
  } catch {
    osChip.textContent = "Sistema no detectado";
  }

  appendLog("info", "NetFix listo. Selecciona una acción para comenzar.");
}

document.querySelectorAll<HTMLButtonElement>("button[data-action]").forEach((btn) => {
  btn.addEventListener("click", () => askConfirm(btn.dataset.action as Action));
});

modalOk.addEventListener("click", () => {
  const action = pendingAction;
  closeModal();
  if (action) void run(action);
});

modalCancel.addEventListener("click", closeModal);
modal.addEventListener("click", (e) => {
  if (e.target === modal) closeModal();
});

$("#btn-clear").addEventListener("click", () => {
  logBox.innerHTML = "";
});

window.addEventListener("DOMContentLoaded", () => {
  void init();
});