/** Núcleo UI: refs DOM, estado compartido y caché de diagnóstico.
 *  Todos los módulos de src/ui importan de aquí (sin ciclos entre sí).
 */
import { createDedup, createTtlCache } from "../utils/async";
import type { Action, AppTraffic, BrowserEntry, DeviceInfo } from "../types";

export const $ = <T extends HTMLElement>(sel: string): T =>
  document.querySelector(sel) as T;

// ─── Constantes compartidas ──────────────────────────────────────

export const CACHE_TTL_MS = 30_000;

// ─── Refs DOM (el módulo se carga con el DOM ya presente) ────────

export const logBox = $("#console-body") as HTMLDivElement;
export const statusBanner = $("#status-banner") as HTMLDivElement;
export const osChip = $("#os-chip") as HTMLSpanElement;
export const modal = $("#modal") as HTMLDivElement;
export const modalTitle = $("#modal-title") as HTMLHeadingElement;
export const modalText = $("#modal-text") as HTMLParagraphElement;
export const modalOk = $("#modal-ok") as HTMLButtonElement;
export const modalCancel = $("#modal-cancel") as HTMLButtonElement;
export const progressBar = $("#progress-bar") as HTMLDivElement;
export const toastContainer = $("#toast-container") as HTMLDivElement;
export const consoleWrapper = $("#console-wrapper") as HTMLDivElement;
export const consoleHeader = $("#console-header") as HTMLDivElement;
export const consoleFilter = $("#console-filter") as HTMLInputElement;
export const consoleCount = $("#console-count") as HTMLSpanElement;
export const shortcutsOverlay = $("#shortcuts-overlay") as HTMLDivElement;

// ─── Estado UI compartido (objeto mutable: evita re-binds) ────────

export type MonitorSort = { key: "name" | "pid" | "connections" | "rx" | "tx"; dir: 1 | -1 };

export const ui = {
  busy: false,
  pendingAction: null as Action | null,
  // Monitor
  monitorRunning: false,
  monitorApps: [] as AppTraffic[],
  monitorTotals: null as { rx: number; tx: number } | null,
  monitorSpeed: null as { rx: number; tx: number } | null,
  lastSnap: null as { rx: number; tx: number; t: number } | null,
  monitorSort: { key: "connections", dir: -1 } as MonitorSort,
  // Historial
  historyBrowserLabel: "",
  historyEntries: [] as BrowserEntry[],
  diagReportLines: [] as string[],
  // Offline / consola
  offlineBannerDismissed: false,
  logCount: 0,
  consoleCollapsed: false,
  logFilterText: "",
  activeToastCount: 0,
  // Escudo
  shieldDevices: [] as DeviceInfo[],
  lang: "es" as "es" | "en",
};

// ─── Caché de diagnóstico (ver src/utils/async.ts) ───────────────

const diagCache = createTtlCache<unknown>(CACHE_TTL_MS);
const dedupCalls = createDedup();

export function getCached<T>(key: string): T | null {
  return diagCache.get(key) as T | null;
}

export function setCache(key: string, data: unknown): void {
  diagCache.set(key, data);
}

/** Invalida una entrada del cache de diagnostico (p. ej. savedwifi tras un
 *  connect: el proximo listado trae el estado real de conexion). */
export function clearCached(key: string): void {
  diagCache.delete(key);
}

export async function deduped<T>(key: string, fn: () => Promise<T>): Promise<T> {
  return dedupCalls<T>(key, fn);
}
