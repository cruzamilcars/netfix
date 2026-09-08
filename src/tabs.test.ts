// @vitest-environment happy-dom
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const html = readFileSync(join(process.cwd(), "index.html"), "utf8")
  .replace(/<script[\s\S]*?<\/script>/gi, "");

document.open();
document.write(html);
document.close();

await import("./main");

const fireKey = (key: string, ctrl = true) =>
  document.dispatchEvent(
    new KeyboardEvent("keydown", { key, ctrlKey: ctrl, bubbles: true }),
  );

const panel = (id: string) => document.getElementById(id) as HTMLElement;
const isVisible = (el: HTMLElement): boolean => !el.classList.contains("hidden");

describe("tabs: clic en pestañas", () => {
  it("arranca en Acciones con el resto ocultas", () => {
    expect(isVisible(panel("tab-actions"))).toBe(true);
    for (const id of ["tab-diag", "tab-monitor", "tab-history", "tab-qos"]) {
      expect(isVisible(panel(id))).toBe(false);
    }
  });

  it("clic en una pestaña la activa y oculta las demás", () => {
    const btn = document.getElementById("tab-btn-diag") as HTMLButtonElement;
    btn.click();
    expect(isVisible(panel("tab-diag"))).toBe(true);
    expect(isVisible(panel("tab-actions"))).toBe(false);
    expect(btn.getAttribute("aria-selected")).toBe("true");
    expect((document.getElementById("tab-btn-actions") as HTMLButtonElement).getAttribute("aria-selected")).toBe("false");
  });

  it("el atajo Ctrl+4 cambia a Historial", () => {
    fireKey("4");
    expect(isVisible(panel("tab-history"))).toBe(true);
    expect(isVisible(panel("tab-diag"))).toBe(false);
    expect(isVisible(panel("tab-qos"))).toBe(false);
  });
});