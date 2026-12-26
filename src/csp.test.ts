import conf from "../src-tauri/tauri.conf.json";
import { describe, expect, it } from "vitest";

// El CSP de la ventana vive en tauri.conf.json y es la unica barrera entre
// el contenido del webview (datos de red que en el peor caso llegan
// manipulados) y el poder de la app. En CSP2, base-uri, form-action y
// object-src NO heredan de default-src: sin declararlos quedan abiertos
// aunque la politica diga "default-src 'self'".
const csp: string = conf.app.security.csp;

describe("CSP de la ventana (tauri.conf.json)", () => {
  it("declara las directives que no heredan de default-src", () => {
    // <base> inyectado reescribe todas las URLs relativas del documento
    // (robo de scripts/recursos): sin base-uri no hay forma de bloquearlo.
    expect(csp).toContain("base-uri 'none'");
    // Un <form> inyectado podia enviar datos a un dominio externo.
    expect(csp).toContain("form-action 'self'");
    // object/embed heredan 'self' de default-src; 'none' es mas estricto
    // y la app no usa plugins.
    expect(csp).toContain("object-src 'none'");
  });

  it("conserva las protecciones existentes sin fuentes comodin", () => {
    expect(csp).toContain("default-src 'self'");
    expect(csp).toContain("connect-src ipc: http://ipc.localhost");
    expect(csp).toContain("img-src 'self' data:");
    // Un '*' en cualquier fuente anularia el resto de la politica.
    expect(csp).not.toMatch(/(^|[\s;])\*/);
  });
});
