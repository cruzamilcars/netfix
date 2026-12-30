// @vitest-environment happy-dom
// El informe exportable ("Informe de diagnostico") se alimenta de diagAdd:
// speed_test y bufferbloat_test renderizaban en la UI pero NO alimentaban el
// informe -> el TXT que el usuario manda a soporte omitia las dos mediciones
// clave de "mi internet va mal". Estos tests cubren el wiring completo
// (invoke mock -> render + diagAdd), no solo funciones puras.
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
// dom.ts captura sus elementos en el import: el stub DOM debe existir
// ANTES de los imports del modulo bajo test (vi.hoisted corre primero).
vi.hoisted(() => {
  document.body.innerHTML = `
<div id="status-banner"></div>
<div id="progress-bar"><div class="progress-bar-fill"></div></div>
<div id="toast-container"></div>
<div id="console-wrapper"></div>
<div id="console-header"></div>
<div id="console-body"></div>
<div id="console-count"></div>
<div id="console-filter"></div>
<div id="os-chip"></div>
<div id="speed-out"></div>
<div id="bufferbloat-out"></div>
<div id="dnscache-out"></div>
<input id="in-trace-host" value="example.com" />
<button id="btn-trace"></button>
<input id="in-nslookup-host" value="example.com" />
<button id="btn-nslookup"></button>
<button id="btn-export-diag" disabled></button>
`;
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));

import { doNslookup, doTrace, exportDiagReport, runBufferbloat, runSpeedTest } from "./diag";
import { showDnsCache } from "./history";
import { ui } from "./dom";

beforeEach(() => {
  // Sin reemplazar el body: dom.ts guarda referencias a los nodos del stub.
  (document.querySelector("#speed-out") as HTMLElement).innerHTML = "";
  (document.querySelector("#bufferbloat-out") as HTMLElement).innerHTML = "";
  ui.diagReportLines.length = 0;
  invokeMock.mockReset();
});

describe("Informe de diagnostico: speed y bufferbloat", () => {
  it("runBufferbloat alimenta el informe con grade e incremento", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "bufferbloat_test") {
        return {
          grade: "B",
          baseline_avg_ms: 20,
          loaded_avg_ms: 80,
          increase_ms: 60,
          load_mbps: 40,
          host: "speed.example",
        };
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await runBufferbloat();

    const report = ui.diagReportLines.join("\n");
    expect(report).toContain("Bufferbloat");
    expect(report).toContain("B");
    expect(report).toContain("60");
    const btn = document.querySelector("#btn-export-diag") as HTMLButtonElement;
    expect(btn.disabled).toBe(false);
  });

  it("runSpeedTest alimenta el informe con mbps y latencia", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "speed_test") {
        return {
          mbps: 300.5,
          upload_mbps: 150.2,
          latency_ms: 12,
          jitter_ms: 1.5,
          target: "speed.example",
        };
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await runSpeedTest();

    const report = ui.diagReportLines.join("\n");
    expect(report).toContain("Velocidad");
    expect(report).toContain("300.5");
    expect(report).toContain("12");
    const btn = document.querySelector("#btn-export-diag") as HTMLButtonElement;
    expect(btn.disabled).toBe(false);
  });

  it("doTrace alimenta el informe con la ruta completa", async () => {
    vi.useFakeTimers();
    try {
      invokeMock.mockImplementation(async (cmd: string) => {
        if (cmd === "trace_route") {
          return "  1     1 ms  192.168.1.1\n  2    12 ms  10.0.0.1\n  3    20 ms  93.184.216.34";
        }
        throw new Error(`comando inesperado: ${cmd}`);
      });

      const p = doTrace();
      await vi.advanceTimersByTimeAsync(300); // dispara el debounce (300 ms)
      await p;

      const report = ui.diagReportLines.join("\n");
      expect(report).toContain("Trace example.com");
      expect(report).toContain("192.168.1.1");
      expect(report).toContain("93.184.216.34");
      const btn = document.querySelector("#btn-export-diag") as HTMLButtonElement;
      expect(btn.disabled).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("doNslookup alimenta el informe con la resolucion", async () => {
    vi.useFakeTimers();
    try {
      invokeMock.mockImplementation(async (cmd: string) => {
        if (cmd === "dns_lookup") {
          return 'Server:  router.local\nAddress:  192.168.1.1\n\nName:    example.com\nAddress:  93.184.216.34';
        }
        throw new Error(`comando inesperado: ${cmd}`);
      });

      const p = doNslookup();
      await vi.advanceTimersByTimeAsync(300);
      await p;

      const report = ui.diagReportLines.join("\n");
      expect(report).toContain("DNS example.com");
      expect(report).toContain("93.184.216.34");
    } finally {
      vi.useRealTimers();
    }
  });

  it("showDnsCache alimenta el informe con las entradas (triagge de envenenamiento)", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dns_cache") {
        return [
          { name: "evil.example", record_type: "A", value: "6.6.6.6" },
          { name: "google.com", record_type: "A", value: "142.250.0.1" },
        ];
      }
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await showDnsCache();

    const report = ui.diagReportLines.join("\n");
    expect(report).toContain("Cache DNS");
    expect(report).toContain("evil.example");
    expect(report).toContain("6.6.6.6");
    expect(report).toContain("2 entradas");
  });

  it("showDnsCache registra la cache vacia tras un flush", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_dns_cache") return [];
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await showDnsCache();

    const report = ui.diagReportLines.join("\n");
    expect(report).toContain("Cache DNS");
    expect(report).toContain("Sin entradas");
  });

  it("exportDiagReport identifica la maquina: OS, hostname y version", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_os_info") {
        return { name: "Windows", detail: "11 Pro 24H2", hostname: "PC-SOPORTE-01" };
      }
      if (cmd === "get_app_version") return "0.12.4";
      if (cmd === "save_export") return "C:/Exports/x.txt";
      throw new Error(`comando inesperado: ${cmd}`);
    });

    await exportDiagReport();

    const saveCall = invokeMock.mock.calls.find((c) => c[0] === "save_export");
    expect(saveCall).toBeDefined();
    const contents = saveCall![1].contents as string;
    expect(contents).toContain("OS: Windows 11 Pro 24H2");
    expect(contents).toContain("Host: PC-SOPORTE-01");
    expect(contents).toContain("NetFix v0.12.4");
  });
});
