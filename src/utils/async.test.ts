import { describe, expect, it, vi } from "vitest";
import { createDedup, createTtlCache, debounce } from "./async";

describe("debounce", () => {
  it("calls once after quiet period", () => {
    vi.useFakeTimers();
    try {
      const fn = vi.fn();
      const d = debounce(fn, 300);
      d("a");
      d("b");
      d("c");
      expect(fn).not.toHaveBeenCalled();
      vi.advanceTimersByTime(300);
      expect(fn).toHaveBeenCalledTimes(1);
      expect(fn).toHaveBeenCalledWith("c");
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("createTtlCache", () => {
  it("returns null on miss, value on hit", () => {
    let now = 1000;
    const c = createTtlCache<string>(30_000, () => now);
    expect(c.get("k")).toBeNull();
    c.set("k", "v");
    expect(c.get("k")).toBe("v");
  });
  it("expires after TTL", () => {
    let now = 1000;
    const c = createTtlCache<string>(30_000, () => now);
    c.set("k", "v");
    now += 30_001;
    expect(c.get("k")).toBeNull();
  });
  it("clear empties the cache", () => {
    const c = createTtlCache<string>(30_000);
    c.set("k", "v");
    c.clear();
    expect(c.get("k")).toBeNull();
  });
});

describe("createDedup", () => {
  it("shares the in-flight promise", async () => {
    const dedup = createDedup();
    let calls = 0;
    const fn = () => {
      calls++;
      return new Promise<string>((res) => setTimeout(() => res("ok"), 10));
    };
    const [a, b] = await Promise.all([dedup("k", fn), dedup("k", fn)]);
    expect(a).toBe("ok");
    expect(b).toBe("ok");
    expect(calls).toBe(1);
  });
  it("allows a new call after settle", async () => {
    const dedup = createDedup();
    let calls = 0;
    const fn = async () => `call-${++calls}`;
    expect(await dedup("k", fn)).toBe("call-1");
    expect(await dedup("k", fn)).toBe("call-2");
  });
  it("propagates rejections and cleans up", async () => {
    const dedup = createDedup();
    const fail = () => Promise.reject(new Error("boom"));
    await expect(dedup("k", fail)).rejects.toThrow("boom");
    const ok = () => Promise.resolve("recovered");
    await expect(dedup("k", ok)).resolves.toBe("recovered");
  });
});
