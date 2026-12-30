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
  const s = String(v).replace(/"/g, '""');
  // CWE-1236 (formula injection): Excel/LibreOffice interpretan como
  // formula una celda que empieza por = + - @ o tab/CR. El titulo y la URL
  // de una pagina visitada son contenido externo (lo controla el sitio) y
  // viajan al export CSV del historial: sin neutralizar, `=HYPERLINK(...)`
  // o `=cmd|...` se ejecutan al abrir el archivo. Prefijo apostrofe (OWASP).
  if (/^[=+\-@\t\r]/.test(s)) {
    return `"'${s}"`;
  }
  return `"${s}"`;
}

/** Escape HTML para interpolaciones dentro de innerHTML/atributos.
 *  Los datos que pintan el Escudo vienen de la red y los controla un
 *  atacante en la LAN: friendlyName/modelName de UPnP y TR-064, descripciones
 *  IGD, entradas ARP, errores de comandos. Sin escape, un gateway malicioso
 *  inyecta script en el webview de Tauri y desde ahi invoca cualquier
 *  comando registrado (leer claves Wi-Fi, cambiar config del router).
 *  Contraparte de csvEscape: mismo texto, contexto de salida distinto. */
export function htmlEscape(v: string): string {
  return v
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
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
