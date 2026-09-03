import { describe, expect, it } from "vitest";
import { csvEscape, fmtBytes, fmtSpeed, relativeTime } from "./format";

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
