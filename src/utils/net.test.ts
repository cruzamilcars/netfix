import { describe, expect, it } from "vitest";
import { isLocalHost } from "./net";

describe("isLocalHost", () => {
  it("accepts loopback names", () => {
    expect(isLocalHost("localhost")).toBe(true);
    expect(isLocalHost("127.0.0.1")).toBe(true);
    expect(isLocalHost("::1")).toBe(true);
    expect(isLocalHost("0.0.0.0")).toBe(true);
  });
  it("accepts RFC1918 ranges", () => {
    expect(isLocalHost("192.168.1.1")).toBe(true);
    expect(isLocalHost("10.0.0.5")).toBe(true);
    expect(isLocalHost("172.16.0.1")).toBe(true);
    expect(isLocalHost("172.31.255.255")).toBe(true);
  });
  it("rejects 172.x outside 16-31", () => {
    expect(isLocalHost("172.15.0.1")).toBe(false);
    expect(isLocalHost("172.32.0.1")).toBe(false);
    expect(isLocalHost("172.999.0.1")).toBe(false);
  });
  it("rejects external and empty", () => {
    expect(isLocalHost("google.com")).toBe(false);
    expect(isLocalHost("8.8.8.8")).toBe(false);
    expect(isLocalHost("")).toBe(false);
    expect(isLocalHost("   ")).toBe(false);
  });
  it("trims and lowercases", () => {
    expect(isLocalHost("  LOCALHOST  ")).toBe(true);
  });
});
