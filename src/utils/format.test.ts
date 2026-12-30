import { describe, expect, it } from "vitest";
import { csvEscape, fmtBytes, fmtSpeed, htmlEscape, relativeTime } from "./format";

describe("fmtBytes", () => {
  it("formats bytes", () => {
    expect(fmtBytes(0)).toBe("0 B");
    expect(fmtBytes(512)).toBe("512 B");
  });
  it("formats KB/MB/GB thresholds", () => {
    expect(fmtBytes(1024)).toBe("1 KB");
    expect(fmtBytes(1536)).toBe("2 KB");
    expect(fmtBytes(1048576)).toBe("1.0 MB");
    expect(fmtBytes(1073741824)).toBe("1.00 GB");
  });
});

describe("fmtSpeed", () => {
  it("appends /s", () => {
    expect(fmtSpeed(0)).toBe("0 B/s");
    expect(fmtSpeed(2048)).toBe("2 KB/s");
  });
});

describe("csvEscape", () => {
  it("wraps in quotes", () => {
    expect(csvEscape("hola")).toBe('"hola"');
  });
  it("doubles inner quotes", () => {
    expect(csvEscape('di "hola"')).toBe('"di ""hola"""');
  });
  it("handles empty", () => {
    expect(csvEscape("")).toBe('""');
  });
  it("neutraliza formula injection (CWE-1236)", () => {
    // El titulo/URL de una pagina visitada es contenido externo: `=cmd|...`
    // en una celda se ejecuta al abrir el CSV en Excel/LibreOffice.
    expect(csvEscape("=cmd|' /C calc'!A0")).toBe("\"'=cmd|' /C calc'!A0\"");
    expect(csvEscape("+1+cmd|' /C calc'!A0")).toBe("\"'+1+cmd|' /C calc'!A0\"");
    expect(csvEscape("@SUM(1)")).toBe("\"'@SUM(1)\"");
    expect(csvEscape("-2+3")).toBe("\"'-2+3\"");
    // Tab/CR de prefijo tambien son interpretados como formula.
    expect(csvEscape("\t=cmd")).toBe("\"'\t=cmd\"");
    expect(csvEscape("\r=cmd")).toBe("\"'\r=cmd\"");
    // Un texto normal con - en medio NO se toca.
    expect(csvEscape("diagnostico-red")).toBe('"diagnostico-red"');
  });
});

describe("htmlEscape", () => {
  it("neutraliza tags de inyeccion", () => {
    expect(htmlEscape("<img src=x onerror=alert(1)>")).toBe(
      "&lt;img src=x onerror=alert(1)&gt;",
    );
    expect(htmlEscape("<script>steal()</script>")).toBe(
      "&lt;script&gt;steal()&lt;/script&gt;",
    );
  });
  it("escapa comillas y ampersand (contextos de atributo)", () => {
    expect(htmlEscape('" onmouseover="x')).toBe("&quot; onmouseover=&quot;x");
    expect(htmlEscape("a&b")).toBe("a&amp;b");
    expect(htmlEscape("it's")).toBe("it&#39;s");
  });
  it("deja pasar texto y unicode de SSID normal", () => {
    expect(htmlEscape("Mi red 5GHz")).toBe("Mi red 5GHz");
    expect(htmlEscape("Café ñ ño")).toBe("Café ñ ño");
    expect(htmlEscape("")).toBe("");
  });
  it("es idempotente para doble escape", () => {
    const once = htmlEscape("<b>");
    expect(htmlEscape(once)).toBe("&amp;lt;b&amp;gt;");
  });
});

describe("relativeTime", () => {
  const NOW = 1_700_000_000_000;
  it("es: ahora / hace Xs / hace Xm", () => {
    expect(relativeTime(NOW - 1000, "es", NOW)).toBe("ahora");
    expect(relativeTime(NOW - 30_000, "es", NOW)).toBe("hace 30s");
    expect(relativeTime(NOW - 120_000, "es", NOW)).toBe("hace 2m");
  });
  it("en: now / Xs ago / Xm ago", () => {
    expect(relativeTime(NOW - 1000, "en", NOW)).toBe("now");
    expect(relativeTime(NOW - 30_000, "en", NOW)).toBe("30s ago");
    expect(relativeTime(NOW - 120_000, "en", NOW)).toBe("2m ago");
  });
  it("falls back to clock time for old timestamps", () => {
    const out = relativeTime(NOW - 3_600_000, "es", NOW);
    expect(out).toMatch(/\d{1,2}:\d{2}/);
  });
});
