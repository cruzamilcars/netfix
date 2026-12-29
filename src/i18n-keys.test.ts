// Guard estatico de i18n: las claves data-i18n / data-i18n-ph / data-i18n-aria
// de index.html (233 usos) no pasan por el compilador — un typo deja el
// elemento SIN TRADUCIR en silencio (el HTML trae el texto ES por defecto, y
// applyI18n salta las claves que no existen). Este test valida que cada clave
// del HTML existe en STRINGS con los dos idiomas no vacios.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { STRINGS } from "./i18n";

const html = readFileSync(fileURLToPath(new URL("../index.html", import.meta.url)), "utf8");

function extractKeys(attr: string): string[] {
  const re = new RegExp(`data-${attr}="([^"]+)"`, "g");
  const keys: string[] = [];
  for (const m of html.matchAll(re)) keys.push(m[1]);
  return keys;
}

describe("claves i18n del HTML", () => {
  const attrs = ["i18n", "i18n-ph", "i18n-aria"];

  it("hay claves que validar (el fixture no se vacio)", () => {
    for (const attr of attrs) {
      expect(extractKeys(attr).length).toBeGreaterThan(0);
    }
  });

  for (const attr of attrs) {
    it(`cada data-${attr} existe en STRINGS con es y en`, () => {
      const missing: string[] = [];
      const incomplete: string[] = [];
      for (const key of extractKeys(attr)) {
        const entry = (STRINGS as Record<string, unknown>)[key];
        if (entry === undefined) {
          missing.push(key);
          continue;
        }
        const pair = entry as string[];
        if (
          !Array.isArray(pair) ||
          pair.length !== 2 ||
          !pair[0].trim() ||
          !pair[1].trim()
        ) {
          incomplete.push(key);
        }
      }
      expect(missing, `claves inexistentes en STRINGS: ${missing.join(", ")}`).toEqual([]);
      expect(incomplete, `claves sin traducion es/en completa: ${incomplete.join(", ")}`).toEqual(
        []
      );
    });
  }
});
