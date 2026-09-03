/** Pure formatting helpers (no DOM, no side effects). */

export function fmtBytes(n: number): string {
  if (n >= 1073741824) return `${(n / 1073741824).toFixed(2)} GB`;
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${n} B`;
}

export function fmtSpeed(n: number): string {
  return `${fmtBytes(n)}/s`;
}

export function csvEscape(v: string): string {
  return `"${String(v).replace(/"/g, '""')}"`;
}

/** Relative timestamp. `lang` switches ahora/hace <-> now/ago. */
export function relativeTime(ts: number, lang: "es" | "en" = "es", now: number = Date.now()): string {
  const diff = now - ts;
  if (diff < 5000) return lang === "es" ? "ahora" : "now";
  if (diff < 60_000) {
    const s = Math.floor(diff / 1000);
    return lang === "es" ? `hace ${s}s` : `${s}s ago`;
  }
  if (diff < 3_600_000) {
    const m = Math.floor(diff / 60_000);
    return lang === "es" ? `hace ${m}m` : `${m}m ago`;
  }
  return new Date(ts).toLocaleTimeString(lang === "es" ? "es-ES" : "en-US", { hour12: false });
}
