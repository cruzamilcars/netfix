import { defineConfig } from "vite";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [tailwindcss()],
  clearScreen: false,
  // Tauri espera un bundle 100% local y offline: sin CDN, sin fetch externo.
  // `base: "./"` genera rutas relativas compatibles con el protocolo asset de Tauri
  // y evita que WebView intente resolver `https://` cuando no hay internet.
  base: "./",
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target: "es2021",
    minify: "esbuild",
    sourcemap: false,
  },
});