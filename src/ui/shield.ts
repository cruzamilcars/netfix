import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import type { DeviceInfo, DnsProfile, RouterStatus, PortMapping, FritzInfo, WifiConfig, RouterAdminResult } from "../types";
import { $, ui } from "./dom";
import { htmlEscape } from "../utils/format";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { setBtnBusy } from "./feedback";

// ────────────────────────────── Dispositivos ────

export async function scanDevices(): Promise<void> {
  const btn = $("#btn-scan-devices") as HTMLButtonElement;
  const box = $("#shield-devices") as HTMLDivElement;
  setBtnBusy(btn, true);
  box.innerHTML = `<div class="text-subtle">${t("escudo.scanning")}</div>`;
  try {
    const devices = await invoke<DeviceInfo[]>("scan_devices");
    ui.shieldDevices = devices;
    renderDeviceTable(devices);
    appendLog("success", `${t("escudo.devices_found")}: ${devices.length}`);
    showToast("success", `${t("escudo.devices_found")}: ${devices.length}`);
  } catch (e) {
    box.innerHTML = `<div class="text-danger">${htmlEscape(String(e))}</div>`;
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

function renderDeviceTable(devices: DeviceInfo[]): void {
  const box = $("#shield-devices") as HTMLDivElement;
  if (devices.length === 0) {
    box.innerHTML = `<div class="text-subtle">${t("escudo.no_devices")}</div>`;
    return;
  }
  let html = `<table class="w-full text-sm"><thead><tr>
    <th class="text-left pb-2">${t("escudo.th_ip")}</th>
    <th class="text-left pb-2">${t("escudo.th_mac")}</th>
    <th class="text-left pb-2">${t("escudo.th_vendor")}</th>
  </tr></thead><tbody>`;
  for (const d of devices) {
    html += `<tr class="border-t border-white/5">
      <td class="py-1.5">${htmlEscape(d.ip)}</td>
      <td class="py-1.5 font-mono text-xs">${htmlEscape(d.mac)}</td>
      <td class="py-1.5 text-subtle">${htmlEscape(d.vendor)}</td>
    </tr>`;
  }
  html += "</tbody></table>";
  box.innerHTML = html;
}

// ────────────────────────────── DNS Profiles ────

let cachedDnsProfiles: DnsProfile[] | null = null;

async function getDnsProfiles(): Promise<DnsProfile[]> {
  if (!cachedDnsProfiles) {
    cachedDnsProfiles = await invoke<DnsProfile[]>("dns_profiles");
  }
  return cachedDnsProfiles;
}

export async function renderDnsProfiles(): Promise<void> {
  const box = $("#shield-dns") as HTMLDivElement;
  try {
    const profiles = await getDnsProfiles();
    let html = '<div class="flex flex-col gap-2">';
    for (const p of profiles) {
      const label = ui.lang === "en" ? p.label_en : p.label_es;
      html += `<button data-dns="${htmlEscape(p.id)}" class="shield-dns-btn text-left px-3 py-2 rounded-lg border border-white/10 hover:border-volt/50 transition">
        <span class="text-sm">${label}</span>
        <span class="text-xs text-subtle ml-2">${htmlEscape(p.servers.join(", ")) || t("escudo.dns_dhcp")}</span>
      </button>`;
    }
    html += "</div>";
    box.innerHTML = html;
    box.querySelectorAll<HTMLButtonElement>("[data-dns]").forEach((btn) => {
      btn.addEventListener("click", () => void applyDns(btn.dataset.dns!));
    });
  } catch (e) {
    box.innerHTML = `<div class="text-danger">${htmlEscape(String(e))}</div>`;
  }
}

async function applyDns(profileId: string): Promise<void> {
  appendLog("info", `${t("escudo.applying_dns")}: ${profileId}...`);
  try {
    const msg = await invoke<string>("apply_dns_profile", { profileId });
    appendLog("success", msg);
    showToast("success", msg);
    // Tras aplicar, refresca el DNS efectivo: la pregunta #1 del usuario es
    // "¿se aplicó de verdad?" y la respuesta viva vale más que el toast.
    void showCurrentDns();
  } catch (e) {
    appendLog("error", String(e));
    showToast("error", String(e));
  }
}

export async function showCurrentDns(): Promise<void> {
  const box = $("#shield-dns-effective") as HTMLDivElement;
  box.innerHTML = `<div class="text-subtle">${t("escudo.dns_effective.checking")}</div>`;
  try {
    const servers = await invoke<string[]>("current_dns_servers");
    if (servers.length === 0) {
      box.innerHTML = `<div class="text-subtle">${t("escudo.dns_effective.none")}</div>`;
      return;
    }
    box.innerHTML = servers
      .map((s) => `<span class="inline-block mr-2 mb-1 px-2 py-0.5 rounded border border-white/10 font-mono text-xs">${htmlEscape(s)}</span>`)
      .join("");
    appendLog("info", `${t("escudo.dns_effective.label")}: ${servers.join(", ")}`);
  } catch (e) {
    box.innerHTML = `<div class="text-danger text-xs">${htmlEscape(String(e))}</div>`;
  }
}

// ────────────────────────────── Router Status ────

export async function checkRouterStatus(): Promise<void> {
  const btn = $("#btn-router-status") as HTMLButtonElement;
  const box = $("#shield-router") as HTMLDivElement;
  setBtnBusy(btn, true);
  box.innerHTML = `<div class="text-subtle">${t("escudo.checking_router")}</div>`;
  try {
    const status = await invoke<RouterStatus>("router_status");
    let html = `<div class="flex flex-col gap-2 text-sm">`;
    html += `<div class="flex justify-between"><span class="text-subtle">${t("escudo.gateway")}</span><span>${htmlEscape(status.gateway)}</span></div>`;
    html += `<div class="flex justify-between"><span class="text-subtle">${t("escudo.router_model")}</span><span>${htmlEscape(status.model)}</span></div>`;
    html += `<div class="flex justify-between"><span class="text-subtle">${t("escudo.latency")}</span><span>${status.latency_ms !== null ? status.latency_ms.toFixed(1) + " ms" : "—"}</span></div>`;
    html += "</div>";
    box.innerHTML = html;
    appendLog("success", `${t("escudo.router_ok")}: ${status.gateway} (${status.model})`);
  } catch (e) {
    box.innerHTML = `<div class="text-danger">${htmlEscape(String(e))}</div>`;
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

// ────────────────────────────── UPnP ────

export async function listUpnpMappings(): Promise<void> {
  const btn = $("#btn-upnp-list") as HTMLButtonElement;
  const box = $("#shield-upnp") as HTMLDivElement;
  setBtnBusy(btn, true);
  box.innerHTML = `<div class="text-subtle">${t("escudo.upnp_scanning")}</div>`;
  try {
    const mappings = await invoke<PortMapping[]>("upnp_list_port_mappings");
    if (mappings.length === 0) {
      box.innerHTML = `<div class="text-subtle">${t("escudo.no_mappings")}</div>`;
      appendLog("info", t("escudo.no_mappings"));
      return;
    }
    let html = `<table class="w-full text-sm"><thead><tr>
      <th class="text-left pb-2">${t("escudo.th_ext_port")}</th>
      <th class="text-left pb-2">${t("escudo.th_proto")}</th>
      <th class="text-left pb-2">${t("escudo.th_internal")}</th>
      <th class="text-left pb-2">${t("escudo.th_desc")}</th>
      <th class="pb-2"></th>
    </tr></thead><tbody>`;
    for (const m of mappings) {
      html += `<tr class="border-t border-white/5">
        <td class="py-1.5">${m.external_port}</td>
        <td class="py-1.5">${htmlEscape(m.protocol)}</td>
        <td class="py-1.5 font-mono text-xs">${htmlEscape(m.internal_ip)}:${m.internal_port}</td>
        <td class="py-1.5 text-subtle">${htmlEscape(m.description)}</td>
        <td class="py-1.5"><button class="upnp-del text-danger text-xs hover:underline" data-port="${m.external_port}" data-proto="${htmlEscape(m.protocol)}">${t("btn.delete")}</button></td>
      </tr>`;
    }
    html += "</tbody></table>";
    box.innerHTML = html;
    box.querySelectorAll<HTMLButtonElement>(".upnp-del").forEach((btn) => {
      btn.addEventListener("click", () => void deleteUpnp(btn.dataset.port!, btn.dataset.proto!));
    });
    appendLog("info", `${t("escudo.mappings_found")}: ${mappings.length}`);
  } catch (e) {
    box.innerHTML = `<div class="text-danger">${htmlEscape(String(e))}</div>`;
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function deleteUpnp(port: string, proto: string): Promise<void> {
  // Confirmación en dos pasos (mismo patrón que delete_browser_history):
  // borrar un mapeo UPnP del router es destructivo con efecto externo —
  // el servicio que dependía del mapeo se rompe. Sin modal, un click
  // accidental en la fila equivocada elimina el mapeo sin vuelta atrás.
  const ok = confirm(`${t("escudo.deleting_mapping")}: ${port}/${proto}?`);
  if (!ok) return;
  appendLog("info", `${t("escudo.deleting_mapping")}: ${port}/${proto}...`);
  try {
    const msg = await invoke<string>("upnp_delete_port_mapping", { externalPort: Number(port), protocol: proto });
    appendLog("success", msg);
    showToast("success", msg);
    void listUpnpMappings();
  } catch (e) {
    appendLog("error", String(e));
    showToast("error", String(e));
  }
}

export function initShield(): void {
  void renderDnsProfiles();
  initFritz();
}

// ────────────────────────────── Fritz!Box Admin ────

let fritzPassword = "";

function initFritz(): void {
  $("#btn-fritz-detect")?.addEventListener("click", () => void detectFritz());
  $("#btn-fritz-set-ssid")?.addEventListener("click", () => void fritzSetSsid());
  $("#btn-fritz-set-channel")?.addEventListener("click", () => void fritzSetChannel());
  $("#btn-fritz-set-pass")?.addEventListener("click", () => void fritzSetPassword());
  $("#btn-open-router")?.addEventListener("click", () => void openRouterPanel());
}

async function detectFritz(): Promise<void> {
  const btn = $("#btn-fritz-detect") as HTMLButtonElement;
  const status = $("#fritz-status") as HTMLDivElement;
  const pass = ($("#fritz-password") as HTMLInputElement).value;
  if (!pass) {
    status.textContent = t("escudo.fritz.need_pass");
    status.className = "mb-3 text-sm text-warn";
    return;
  }
  fritzPassword = pass;
  setBtnBusy(btn, true);
  status.textContent = t("escudo.fritz.detecting");
  status.className = "mb-3 text-sm text-subtle";
  try {
    const info = await invoke<FritzInfo>("detect_fritz", { password: pass });
    if (info.detected) {
      status.innerHTML = `<span class="text-ok">Fritz!Box detectado:</span> ${htmlEscape(info.model)} (FW ${htmlEscape(info.firmware)}) - ${htmlEscape(info.ip)}`;
      status.className = "mb-3 text-sm";
      ($("#fritz-wifi-section") as HTMLElement).classList.remove("hidden");
      void fritzGetWifi();
      appendLog("success", `Fritz!Box: ${info.model} (${info.ip})`);
    } else {
      status.textContent = t("escudo.fritz.not_fritz");
      status.className = "mb-3 text-sm text-subtle";
      ($("#fritz-wifi-section") as HTMLElement).classList.add("hidden");
    }
  } catch (e) {
    status.textContent = String(e);
    status.className = "mb-3 text-sm text-danger";
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}

async function fritzGetWifi(): Promise<void> {
  try {
    const cfg = await invoke<WifiConfig>("fritz_get_wifi", { password: fritzPassword });
    ($("#fritz-ssid") as HTMLInputElement).value = cfg.ssid;
    ($("#fritz-channel") as HTMLInputElement).value = cfg.channel;
    appendLog("info", `Wi-Fi: SSID=${cfg.ssid}, Ch=${cfg.channel}, Enc=${cfg.encryption}`);
  } catch (e) {
    appendLog("error", String(e));
  }
}

async function fritzSetSsid(): Promise<void> {
  const ssid = ($("#fritz-ssid") as HTMLInputElement).value.trim();
  if (!ssid) { showToast("warn", t("escudo.fritz.need_ssid")); return; }
  appendLog("info", `${t("escudo.changing_ssid")}: ${ssid}...`);
  try {
    const r = await invoke<RouterAdminResult>("fritz_set_ssid", { password: fritzPassword, newSsid: ssid });
    if (r.ok) { appendLog("success", r.message); showToast("success", r.message); }
    else { appendLog("error", r.message); showToast("error", r.message); }
  } catch (e) { appendLog("error", String(e)); showToast("error", String(e)); }
}

async function fritzSetChannel(): Promise<void> {
  const ch = Number(($("#fritz-channel") as HTMLInputElement).value);
  if (!ch || ch < 1 || ch > 165) { showToast("warn", t("escudo.fritz.need_channel")); return; }
  appendLog("info", `${t("escudo.changing_channel")}: ${ch}...`);
  try {
    const r = await invoke<RouterAdminResult>("fritz_set_channel", { password: fritzPassword, channel: ch });
    if (r.ok) { appendLog("success", r.message); showToast("success", r.message); }
    else { appendLog("error", r.message); showToast("error", r.message); }
  } catch (e) { appendLog("error", String(e)); showToast("error", String(e)); }
}

async function fritzSetPassword(): Promise<void> {
  const newPass = ($("#fritz-new-pass") as HTMLInputElement).value;
  if (!newPass || newPass.length > 63) { showToast("warn", t("escudo.fritz.need_new_pass")); return; }
  appendLog("info", `${t("escudo.changing_wifi_pass")}...`);
  try {
    const r = await invoke<RouterAdminResult>("fritz_set_password", { currentPassword: fritzPassword, newPassword: newPass });
    if (r.ok) { appendLog("success", r.message); showToast("success", r.message); }
    else { appendLog("error", r.message); showToast("error", r.message); }
  } catch (e) { appendLog("error", String(e)); showToast("error", String(e)); }
}

async function openRouterPanel(): Promise<void> {
  try {
    const url = await invoke<string>("open_router_panel");
    appendLog("info", `${t("escudo.opening_router")}: ${url}`);
  } catch (e) { appendLog("error", String(e)); showToast("error", String(e)); }
}
