import { describe, expect, it } from "vitest";
import { allKeys, getLang, setLang, t } from "./i18n";

describe("i18n dictionary", () => {
  it("every key resolves in both languages", () => {
    for (const key of allKeys()) {
      setLang("es");
      const es = t(key);
      setLang("en");
      const en = t(key);
      expect(es, key).toBeTruthy();
      expect(en, key).toBeTruthy();
    }
    setLang("es");
  });
  it("at least the core UI is translated", () => {
    expect(allKeys().length).toBeGreaterThan(80);
  });
});

describe("setLang/getLang", () => {
  it("switches and reports", () => {
    setLang("en");
    expect(getLang()).toBe("en");
    expect(t("nav.actions")).toBe("Actions");
    setLang("es");
    expect(getLang()).toBe("es");
    expect(t("nav.actions")).toBe("Acciones");
  });
});
