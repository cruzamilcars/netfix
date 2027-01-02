/** Diagnóstico: netinfo, Wi-Fi, ping/trace/nslookup, informe exportable. */
import { invoke } from "@tauri-apps/api/core";
import { debounce } from "../utils/async";
import { isLocalHost } from "../utils/net";
import { t, tf } from "../i18n";
import { htmlEscape } from "../utils/format";
import type { ArpCheck, BatteryHealth, BufferbloatResult, DiskHealth, HostsEntry, NetworkInfo, OsInfo, PingMonitorResult, PingResult, PostureCheck, SavedNetwork, SpeedResult, SpoolerStatus, StartupItem, SystemUptime, WifiInfo, WifiPassword, WifiScan, WolResult } from "../types";
import { $, clearCached, getCached, setCache, deduped, ui } from "./dom";
import { appendLog } from "./console";
import { showToast } from "./toasts";
import { showProgress, hideProgress, setBtnBusy } from "./feedback";

export function cardRow(label: string, value: string): HTMLElement {
  const row = document.createElement("div");
  row.className = "flex items-start justify-between gap-3 rounded-lg bg-slate-900/50 px-3 py-2 text-xs";
  const l = document.createElement("span");
  l.className = "shrink-0 text-slate-500";
  l.textContent = label;
  const v = document.createElement("span");
  v.className = "break-all text-right text-slate-200";
  v.textContent = value;
  row.append(l, v);
  return row;
}

export function spinnerEl(): HTMLElement {
  const s = document.createElement("span");
  s.className = "spinner";
  return s;
}

export function hostValue(id: string): string {
  const v = $(id) as HTMLInputElement;
  return v.value.trim();
}

export function diagAdd(section: string, body: string): void {
  ui.diagReportLines.push(`── ${section} ──`, body, "");
  (document.querySelector("#btn-export-diag") as HTMLButtonElement).disabled = false;
}

export async function exportDiagReport(): Promise<void> {
  const stamp2 = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
  // Cabecera de identificacion: soporte pregunta "de que maquina es" y
  // "que version" antes de leer el diagnostico. Si el OS/hostname no se
  // resuelven, el informe sigue (la seccion omitida no es un error).
  let hostHeader = "";
  try {
    const os = await invoke<OsInfo>("get_os_info");
    const version = await invoke<string>("get_app_version");
    const hostPart = os.hostname ? ` - Host: ${os.hostname}` : "";
    hostHeader = `OS: ${os.name} ${os.detail}${hostPart} - NetFix v${version}\n`;
  } catch {
    hostHeader = ""; // el informe es mas util sin cabecera que sin cuerpo
  }
  const contents = `NetFix - Informe de diagnóstico\nGenerado: ${new Date().toLocaleString("es-ES")}\n${hostHeader}\n` + ui.diagReportLines.join("\n");
  try {
    await invoke("save_export", { filename: `netfix_diagnostico_${stamp2}.txt`, contents });
    showToast("success", t("toast.diag_exported"));
  } catch (err) {
    appendLog("error", String(err));
  }
}

export async function showNetInfo(): Promise<void> {
  const box = $("#netinfo-out") as HTMLDivElement;

  const cached = getCached<NetworkInfo>("netinfo");
  if (cached) {
    renderNetInfo(box, cached);
    showToast("info", t("toast.net_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const info = await deduped("netinfo", () => invoke<NetworkInfo>("get_network_info"));
    setCache("netinfo", info);
    renderNetInfo(box, info);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function renderNetInfo(box: HTMLDivElement, info: NetworkInfo): void {
  box.innerHTML = "";
  let report = `OS: ${info.os}\n`;
  if (info.interfaces.length === 0) {
    box.append(cardRow(t("row.system"), info.os), cardRow(t("row.status"), t("row.no_iface")));
    report += "Sin interfaces activas detectadas\n";
    diagAdd("Estado de la red", report);
    return;
  }
  for (const iface of info.interfaces) {
    const h = document.createElement("div");
    h.className = "text-xs font-semibold uppercase tracking-wide text-cyan-300";
    h.textContent = iface.name;
    box.append(h);
    if (iface.mac) box.append(cardRow("MAC", iface.mac));
    box.append(cardRow("IP", iface.ipv4.join(", ") || "—"));
    box.append(cardRow("Gateway", iface.gateway.join(", ") || "—"));
    box.append(cardRow("DNS", iface.dns.join(", ") || "—"));
    report += `${iface.name}: IP=${iface.ipv4.join("/")} GW=${iface.gateway.join("/") || "—"} DNS=${iface.dns.join("/") || "—"}${iface.mac ? ` MAC=${iface.mac}` : ""}\n`;
  }
  diagAdd("Estado de la red", report);
}

export async function showWifiInfo(): Promise<void> {
  const box = $("#wifi-out") as HTMLDivElement;

  const cached = getCached<WifiInfo>("wifi");
  if (cached) {
    renderWifiInfo(box, cached);
    showToast("info", t("toast.wifi_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const w = await deduped("wifi", () => invoke<WifiInfo>("get_wifi_info"));
    setCache("wifi", w);
    renderWifiInfo(box, w);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function renderWifiInfo(box: HTMLDivElement, w: WifiInfo): void {
  box.innerHTML = "";
  if (!w.connected) {
    box.append(cardRow(t("row.status"), t("row.no_wifi")));
    return;
  }
  box.append(cardRow(t("row.ssid"), w.ssid ?? "—"));
  if (w.bssid) box.append(cardRow("BSSID", w.bssid));
  if (w.signal_percent != null) box.append(cardRow(t("row.signal"), `${w.signal_percent}%`));
  if (w.signal_dbm != null) box.append(cardRow(t("row.signal"), `${w.signal_dbm} dBm`));
  box.append(cardRow(t("row.channel"), [w.channel, w.band].filter(Boolean).join(" · ") || "—"));
  if (w.radio_type) box.append(cardRow("Radio", w.wifi_generation ? `${w.radio_type} · ${w.wifi_generation}` : w.radio_type));
  else if (w.wifi_generation) box.append(cardRow(t("wifi.gen"), w.wifi_generation));
  if (w.auth) box.append(cardRow(t("row.security"), w.security_level ? `${w.auth} · ${secLabel(w.security_level)}` : w.auth));
  if (w.rx_rate_mbps != null || w.tx_rate_mbps != null) box.append(cardRow(t("row.speed"), `${w.rx_rate_mbps ?? "?"} ↓ / ${w.tx_rate_mbps ?? "?"} ↑ Mbps`));
  diagAdd(`Wi-Fi ${w.ssid ?? ""}`, `Señal: ${w.signal_percent != null ? w.signal_percent + "%" : w.signal_dbm + " dBm"} · Canal: ${w.channel ?? "—"} · ${w.band ?? ""} · ${w.radio_type ?? ""}${w.wifi_generation ? ` (${w.wifi_generation})` : ""} · ${w.auth ?? ""}${w.security_level ? ` [${secLabel(w.security_level)}]` : ""}`);
}

function secLabel(level: string): string {
  switch (level) {
    case "best": return t("wifi.sec.best");
    case "good": return t("wifi.sec.good");
    case "fair": return t("wifi.sec.fair");
    case "weak": return t("wifi.sec.weak");
    case "open": return t("wifi.sec.open");
    default: return level;
  }
}

export async function showDiskHealth(): Promise<void> {
  const box = $("#disk-out") as HTMLDivElement;

  const cached = getCached<DiskHealth[]>("diskhealth");
  if (cached) {
    renderDiskHealth(box, cached);
    showToast("info", t("toast.disk_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const disks = await deduped("diskhealth", () => invoke<DiskHealth[]>("disk_health"));
    setCache("diskhealth", disks);
    renderDiskHealth(box, disks);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function diskStatusLabel(status: string): string {
  switch (status) {
    case "ok": return t("disk.status.ok");
    case "warning": return t("disk.status.warning");
    case "failing": return t("disk.status.failing");
    case "unsupported": return t("disk.status.unsupported");
    default: return t("disk.status.unknown");
  }
}

function renderDiskHealth(box: HTMLDivElement, disks: DiskHealth[]): void {
  box.innerHTML = "";
  if (disks.length === 0) {
    box.append(cardRow(t("row.status"), t("disk.none")));
    diagAdd("Salud de discos", "Sin discos reportados\n");
    return;
  }
  let report = "";
  for (const d of disks) {
    const size = d.size_gb != null ? ` · ${d.size_gb} GB` : "";
    const media = d.media ? ` · ${d.media}` : "";
    box.append(cardRow(d.name || t("disk.unnamed"), `${diskStatusLabel(d.status)}${size}${media}`));
    report += `${d.name || "-"}: ${diskStatusLabel(d.status)}${size}${media}\n`;
  }
  diagAdd("Salud de discos", report);
}

export async function showBatteryHealth(): Promise<void> {
  const box = $("#battery-out") as HTMLDivElement;

  const cached = getCached<BatteryHealth>("battery");
  if (cached) {
    renderBatteryHealth(box, cached);
    showToast("info", t("toast.battery_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const bat = await deduped("battery", () => invoke<BatteryHealth>("battery_health"));
    setCache("battery", bat);
    renderBatteryHealth(box, bat);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function batteryStatusLabel(status: string): string {
  switch (status) {
    case "ok": return t("battery.status.ok");
    case "degraded": return t("battery.status.degraded");
    case "critical": return t("battery.status.critical");
    default: return t("battery.status.unknown");
  }
}

function renderBatteryHealth(box: HTMLDivElement, bat: BatteryHealth): void {
  box.innerHTML = "";
  if (!bat.present) {
    box.append(cardRow(t("row.status"), t("battery.absent")));
    diagAdd("Batería", "Sin batería detectada\n");
    return;
  }
  const health = bat.health_percent != null ? `${bat.health_percent}%` : "-";
  const cycles = bat.cycle_count != null ? ` · ${bat.cycle_count} ${t("battery.cycles")}` : "";
  box.append(cardRow(t("battery.health"), `${batteryStatusLabel(bat.status)} · ${health}${cycles}`));
  if (bat.design_capacity != null && bat.full_capacity != null) {
    box.append(cardRow(t("battery.capacity"), `${bat.full_capacity} / ${bat.design_capacity}`));
  }
  diagAdd("Batería", `Estado: ${batteryStatusLabel(bat.status)} · Salud: ${health}${bat.cycle_count != null ? ` · Ciclos: ${bat.cycle_count}` : ""}\n`);
}

export async function showStartupItems(): Promise<void> {
  const box = $("#startup-out") as HTMLDivElement;

  const cached = getCached<StartupItem[]>("startup");
  if (cached) {
    renderStartupItems(box, cached);
    showToast("info", t("toast.startup_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const items = await deduped("startup", () => invoke<StartupItem[]>("startup_items"));
    setCache("startup", items);
    renderStartupItems(box, items);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function startupSourceLabel(source: string): string {
  switch (source) {
    case "hkcu_run": return t("startup.source.hkcu");
    case "hklm_run": return t("startup.source.hklm");
    case "launch_agent_user": return t("startup.source.agent_user");
    case "launch_agent_system": return t("startup.source.agent_system");
    case "launch_daemon": return t("startup.source.daemon");
    default: return source;
  }
}

function renderStartupItems(box: HTMLDivElement, items: StartupItem[]): void {
  box.innerHTML = "";
  if (items.length === 0) {
    box.append(cardRow(t("row.status"), t("startup.none")));
    diagAdd("Arranque", "Sin programas de arranque detectados\n");
    return;
  }
  let report = "";
  for (const item of items) {
    const detail = item.detail ? ` · ${item.detail}` : "";
    const row = cardRow(item.name, `${startupSourceLabel(item.source)}${detail}`);
    // Deshabilitar en dos pasos: primer clic arma ("¿Seguro?"), segundo ejecuta.
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "ml-2 shrink-0 rounded border border-white/10 px-2 py-0.5 text-[11px] text-slate-300 hover:border-red-400/60 hover:text-red-300";
    btn.textContent = t("startup.disable");
    btn.addEventListener("click", () => {
      if (!btn.dataset.armed) {
        btn.dataset.armed = "1";
        btn.textContent = t("startup.disable_confirm");
        btn.classList.add("border-red-400/60", "text-red-300");
        window.setTimeout(() => {
          delete btn.dataset.armed;
          btn.textContent = t("startup.disable");
          btn.classList.remove("border-red-400/60", "text-red-300");
        }, 4000);
        return;
      }
      void (async () => {
        btn.disabled = true;
        try {
          await invoke("startup_disable", { name: item.name, source: item.source });
          appendLog("success", tf("startup.disabled", { name: item.name }));
          showToast("success", tf("startup.disabled", { name: item.name }));
          const remaining = items.filter((i) => i.name !== item.name || i.source !== item.source);
          setCache("startup", remaining);
          renderStartupItems(box, remaining);
        } catch (e) {
          appendLog("error", String(e));
          showToast("error", String(e));
          btn.disabled = false;
          delete btn.dataset.armed;
          btn.textContent = t("startup.disable");
        }
      })();
    });
    row.append(btn);
    box.append(row);
    report += `${item.name} [${startupSourceLabel(item.source)}]${item.detail ? `: ${item.detail}` : ""}\n`;
  }
  diagAdd("Arranque", report);
}

export async function showSecurityPosture(): Promise<void> {
  const box = $("#posture-out") as HTMLDivElement;

  const cached = getCached<PostureCheck[]>("posture");
  if (cached) {
    renderSecurityPosture(box, cached);
    showToast("info", t("toast.posture_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const checks = await deduped("posture", () => invoke<PostureCheck[]>("security_posture"));
    setCache("posture", checks);
    renderSecurityPosture(box, checks);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function postureIdLabel(id: string): string {
  switch (id) {
    case "firewall_domain": return t("posture.firewall_domain");
    case "firewall_private": return t("posture.firewall_private");
    case "firewall_public": return t("posture.firewall_public");
    case "firewall_macos": return t("posture.firewall_macos");
    case "defender_realtime": return t("posture.defender");
    case "uac": return t("posture.uac");
    case "rdp": return t("posture.rdp");
    case "smb1": return t("posture.smb1");
    case "sip": return t("posture.sip");
    default: return id;
  }
}

function postureStatusLabel(status: string): string {
  switch (status) {
    case "ok": return t("posture.status.ok");
    case "risk": return t("posture.status.risk");
    default: return t("posture.status.unknown");
  }
}

function renderSecurityPosture(box: HTMLDivElement, checks: PostureCheck[]): void {
  box.innerHTML = "";
  if (checks.length === 0) {
    box.append(cardRow(t("row.status"), t("posture.none")));
    diagAdd("Postura de seguridad", "Sin comprobaciones disponibles\n");
    return;
  }
  let report = "";
  for (const c of checks) {
    const row = cardRow(postureIdLabel(c.id), postureStatusLabel(c.status));
    if (c.status === "risk") {
      // Corregir en dos pasos (igual que Deshabilitar en Arranque): puede
      // disparar UAC en Windows; el backend valida la whitelist de ids.
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "ml-2 shrink-0 rounded border border-white/10 px-2 py-0.5 text-[11px] text-slate-300 hover:border-red-400/60 hover:text-red-300";
      btn.textContent = t("posture.fix");
      btn.addEventListener("click", () => {
        if (!btn.dataset.armed) {
          btn.dataset.armed = "1";
          btn.textContent = t("posture.fix_confirm");
          btn.classList.add("border-red-400/60", "text-red-300");
          window.setTimeout(() => {
            delete btn.dataset.armed;
            btn.textContent = t("posture.fix");
            btn.classList.remove("border-red-400/60", "text-red-300");
          }, 4000);
          return;
        }
        void (async () => {
          btn.disabled = true;
          try {
            await invoke("posture_fix", { checkId: c.id });
            appendLog("success", tf("posture.fixed", { name: postureIdLabel(c.id) }));
            showToast("success", tf("posture.fixed", { name: postureIdLabel(c.id) }));
            // Recarga fresca (sin cache): el estado acaba de cambiar.
            const fresh = await invoke<PostureCheck[]>("security_posture");
            setCache("posture", fresh);
            renderSecurityPosture(box, fresh);
          } catch (e) {
            appendLog("error", String(e));
            showToast("error", String(e));
            btn.disabled = false;
            delete btn.dataset.armed;
            btn.textContent = t("posture.fix");
          }
        })();
      });
      row.append(btn);
    }
    box.append(row);
    report += `${postureIdLabel(c.id)}: ${postureStatusLabel(c.status)}\n`;
  }
  diagAdd("Postura de seguridad", report);
}

export async function showSystemUptime(): Promise<void> {
  const box = $("#uptime-out") as HTMLDivElement;

  const cached = getCached<SystemUptime>("uptime");
  if (cached) {
    renderSystemUptime(box, cached);
    showToast("info", t("toast.uptime_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const up = await deduped("uptime", () => invoke<SystemUptime>("system_uptime"));
    setCache("uptime", up);
    renderSystemUptime(box, up);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function formatUptime(totalSeconds: number): string {
  const days = Math.floor(totalSeconds / 86400);
  const hours = Math.floor((totalSeconds % 86400) / 3600);
  const mins = Math.floor((totalSeconds % 3600) / 60);
  if (days > 0) {
    return tf("uptime.days", { d: String(days), h: String(hours) });
  }
  if (hours > 0) {
    return tf("uptime.hours", { h: String(hours), m: String(mins) });
  }
  return tf("uptime.mins", { m: String(Math.max(mins, 1)) });
}

function renderSystemUptime(box: HTMLDivElement, up: SystemUptime): void {
  box.innerHTML = "";
  const uptimeText = up.uptime_seconds != null ? formatUptime(up.uptime_seconds) : t("uptime.unknown");
  const rebootText =
    up.reboot_pending === true
      ? t("uptime.reboot_pending")
      : up.reboot_pending === false
        ? t("uptime.reboot_none")
        : t("uptime.unknown");
  box.append(cardRow(t("uptime.label"), uptimeText));
  box.append(cardRow(t("uptime.reboot_label"), rebootText));
  diagAdd("Sistema", `${t("uptime.label")}: ${uptimeText} · ${t("uptime.reboot_label")}: ${rebootText}\n`);
}

export async function showHostsAudit(): Promise<void> {
  const box = $("#hosts-out") as HTMLDivElement;

  const cached = getCached<HostsEntry[]>("hosts");
  if (cached) {
    renderHostsAudit(box, cached);
    showToast("info", t("toast.hosts_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const entries = await deduped("hosts", () => invoke<HostsEntry[]>("hosts_audit"));
    setCache("hosts", entries);
    renderHostsAudit(box, entries);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function hostsStatusLabel(status: string): string {
  switch (status) {
    case "risk": return t("hosts.status.risk");
    case "local_block": return t("hosts.status.local_block");
    default: return t("hosts.status.ok");
  }
}

function renderHostsAudit(box: HTMLDivElement, entries: HostsEntry[]): void {
  box.innerHTML = "";
  if (entries.length === 0) {
    box.append(cardRow(t("row.status"), t("hosts.none")));
    diagAdd("Hosts", "Sin entradas\n");
    return;
  }
  const risks = entries.filter((e) => e.status === "risk");
  let report = `${entries.length} entradas, ${risks.length} en riesgo\n`;
  // Primero los riesgos: son la razon de abrir la tarjeta.
  const ordered = [...risks, ...entries.filter((e) => e.status !== "risk")];
  for (const e of ordered) {
    box.append(cardRow(e.hostname, `${e.ip} · ${hostsStatusLabel(e.status)}`));
    report += `${e.hostname} -> ${e.ip} [${hostsStatusLabel(e.status)}]\n`;
  }
  diagAdd("Hosts", report);
}

export async function showArpWatch(): Promise<void> {
  const box = $("#arp-out") as HTMLDivElement;

  const cached = getCached<ArpCheck[]>("arpwatch");
  if (cached) {
    renderArpWatch(box, cached);
    showToast("info", t("toast.arp_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const checks = await deduped("arpwatch", () => invoke<ArpCheck[]>("arp_watch"));
    setCache("arpwatch", checks);
    renderArpWatch(box, checks);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function arpIdLabel(id: string): string {
  switch (id) {
    case "duplicate_ip": return t("arp.duplicate_ip");
    case "mac_fanout": return t("arp.mac_fanout");
    case "gateway_arp": return t("arp.gateway");
    default: return id;
  }
}

function renderArpWatch(box: HTMLDivElement, checks: ArpCheck[]): void {
  box.innerHTML = "";
  if (checks.length === 0) {
    box.append(cardRow(t("row.status"), t("arp.none")));
    diagAdd("ARP", "Sin comprobaciones disponibles\n");
    return;
  }
  let report = "";
  for (const c of checks) {
    const detail = c.detail ? ` · ${c.detail}` : "";
    box.append(cardRow(arpIdLabel(c.id), `${postureStatusLabel(c.status)}${detail}`));
    report += `${arpIdLabel(c.id)}: ${postureStatusLabel(c.status)}${detail}\n`;
  }
  diagAdd("ARP", report);
}

export async function runSpeedTest(): Promise<void> {
  const box = $("#speed-out") as HTMLDivElement;
  // Sin cache a proposito: una medicion cacheada miente sobre la red actual.
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const r = await invoke<SpeedResult>("speed_test", { url: null });
    box.innerHTML = "";
    box.append(cardRow(t("speed.download"), `${r.mbps} Mbps`));
    // Subida/latencia/jitter: null cuando la URL propia no los soporta
    // (el backend los devuelve honestamente en vez de 0 inventado).
    if (r.upload_mbps != null) box.append(cardRow(t("speed.upload"), `${r.upload_mbps} Mbps`));
    if (r.latency_ms != null) box.append(cardRow(t("speed.latency"), `${r.latency_ms} ms`));
    if (r.jitter_ms != null) box.append(cardRow(t("speed.jitter"), `${r.jitter_ms} ms`));
    box.append(cardRow(t("speed.target"), r.target));
    // El informe exportable debe llevar la medicion completa: soporte/ISP
    // pide velocidad + latencia + jitter, y sin esto el TXT omitia la
    // seccion entera (el bufferbloat si alimentaba el informe).
    diagAdd(
      "Velocidad",
      `Descarga: ${r.mbps} Mbps${r.upload_mbps != null ? ` - Subida: ${r.upload_mbps} Mbps` : ""}${r.latency_ms != null ? ` - Latencia: ${r.latency_ms} ms${r.jitter_ms != null ? ` (jitter ${r.jitter_ms} ms)` : ""}` : ""} - Destino: ${r.target}\n`,
    );
    appendLog("success", tf("speed.measured", { mbps: String(r.mbps) }));
    if (r.upload_mbps != null) appendLog("success", tf("speed.measured_up", { mbps: String(r.upload_mbps) }));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    hideProgress();
  }
}

function bufferbloatGradeLabel(grade: BufferbloatResult["grade"]): string {
  switch (grade) {
    case "A": return t("bufferbloat.grade.A");
    case "B": return t("bufferbloat.grade.B");
    case "C": return t("bufferbloat.grade.C");
    case "D": return t("bufferbloat.grade.D");
    default: return t("bufferbloat.grade.unknown");
  }
}

export async function runBufferbloat(): Promise<void> {
  const box = $("#bufferbloat-out") as HTMLDivElement;
  // Sin cache a proposito: el bufferbloat depende del trafico de este momento.
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    // Reposo + descarga sostenida + ping bajo carga: ~12 s de backend.
    const r = await invoke<BufferbloatResult>("bufferbloat_test");
    box.innerHTML = "";
    box.append(cardRow(t("bufferbloat.grade"), bufferbloatGradeLabel(r.grade)));
    if (r.baseline_avg_ms != null) box.append(cardRow(t("bufferbloat.baseline"), `${r.baseline_avg_ms} ms`));
    if (r.loaded_avg_ms != null) box.append(cardRow(t("bufferbloat.loaded"), `${r.loaded_avg_ms} ms`));
    if (r.increase_ms != null) {
      const pct = r.increase_pct != null ? ` (+${r.increase_pct}%)` : "";
      box.append(cardRow(t("bufferbloat.increase"), `${r.increase_ms} ms${pct}`));
    }
    if (r.load_mbps != null) box.append(cardRow(t("bufferbloat.load"), `${r.load_mbps} Mbps`));
    box.append(cardRow(t("bufferbloat.host"), r.host));
    appendLog("success", tf("bufferbloat.measured", { ms: r.increase_ms != null ? String(r.increase_ms) : "-", grade: r.grade }));
    diagAdd(
      "Bufferbloat",
      `Grado ${r.grade} - reposo: ${r.baseline_avg_ms ?? "-"} ms - carga: ${r.loaded_avg_ms ?? "-"} ms - incremento: ${r.increase_ms ?? "-"} ms${r.increase_pct != null ? ` (+${r.increase_pct}%)` : ""} - carga aplicada: ${r.load_mbps ?? "-"} Mbps\n`,
    );
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    hideProgress();
  }
}

// ───────────────── Escaneo de canales Wi-Fi ─────────────────

export async function showWifiScan(): Promise<void> {
  const box = $("#wifi-scan-out") as HTMLDivElement;
  // Sin cache a proposito: la congestion del vecindario cambia cada hora.
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const scan = await deduped("wifi_scan", () => invoke<WifiScan>("wifi_scan"));
    renderWifiScan(box, scan);
    appendLog("success", tf("wifi.scan.logged", { n: String(scan.aps.length) }));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    appendLog("error", String(e));
  } finally {
    hideProgress();
  }
}

function renderWifiScan(box: HTMLDivElement, scan: WifiScan): void {
  box.innerHTML = "";
  // La recomendacion es la respuesta a "en que canal pongo el router?".
  const recommendation =
    scan.note === "improve" && scan.best_channel != null
      ? tf("wifi.scan.channel_val", { channel: String(scan.best_channel) })
      : scan.note === "optimal"
        ? t("wifi.scan.optimal")
        : scan.note === "few_aps"
          ? t("wifi.scan.few")
          : t("wifi.scan.none");
  box.append(cardRow(t("wifi.scan.recommend"), recommendation));
  if (scan.current_channel != null) {
    box.append(cardRow(t("row.channel"), String(scan.current_channel)));
  }
  if (scan.aps.length === 0) return;

  let html = `<table class="w-full text-sm"><thead><tr>
    <th class="text-left pb-2">${t("wifi.scan.th_ssid")}</th>
    <th class="text-left pb-2">${t("wifi.scan.th_channel")}</th>
    <th class="text-right pb-2">${t("wifi.scan.th_signal")}</th>
  </tr></thead><tbody>`;
  for (const ap of scan.aps) {
    const isCurrent = scan.current_ssid != null && ap.ssid === scan.current_ssid;
    html += `<tr class="border-t border-white/5">
      <td class="py-1.5">${htmlEscape(ap.ssid || t("wifi.scan.hidden"))}${isCurrent ? " *" : ""}</td>
      <td class="py-1.5 font-mono text-xs">${ap.channel} · ${htmlEscape(ap.band)}</td>
      <td class="py-1.5 text-right font-mono text-xs">${ap.signal}%</td>
    </tr>`;
  }
  html += "</tbody></table>";
  const table = document.createElement("div");
  table.innerHTML = html;
  box.append(table);
  diagAdd(
    "Wi-Fi scan",
    `${scan.aps.length} APs · ${t("row.channel")} actual: ${scan.current_channel ?? "-"} · ${recommendation}`,
  );
}

export async function showSavedWifiNetworks(): Promise<void> {
  const box = $("#savedwifi-out") as HTMLDivElement;

  const cached = getCached<SavedNetwork[]>("savedwifi");
  if (cached) {
    renderSavedWifiNetworks(box, cached);
    showToast("info", t("toast.savedwifi_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const nets = await deduped("savedwifi", () => invoke<SavedNetwork[]>("saved_wifi_networks"));
    setCache("savedwifi", nets);
    renderSavedWifiNetworks(box, nets);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

/** Conecta a una red GUARDADA por SSID (el backend valida y ejecuta
 * netsh/nmcli). El usuario copia el SSID de la card de arriba o lo escribe. */
export async function connectToSavedNetwork(): Promise<void> {
  const input = $("#in-saved-connect") as HTMLInputElement;
  const ssid = input.value.trim();
  if (!ssid) {
    showToast("warn", t("log.needs_proc"));
    return;
  }
  setBtnBusy($("#btn-saved-connect") as HTMLButtonElement, true);
  try {
    await invoke("connect_saved_network", { ssid });
    appendLog("success", tf("savedwifi.connecting", { ssid }));
    showToast("success", tf("savedwifi.connecting", { ssid }));
    // El estado de conexion cambia: invalido el cache para que el proximo
    // listado traiga el estado real.
    clearCached("savedwifi");
  } catch (e) {
    appendLog("error", String(e));
    showToast("error", String(e));
  }
}

function renderSavedWifiNetworks(box: HTMLDivElement, nets: SavedNetwork[]): void {
  box.innerHTML = "";
  if (nets.length === 0) {
    box.append(cardRow(t("row.status"), t("savedwifi.none")));
    diagAdd("Redes guardadas", "Sin perfiles\n");
    return;
  }
  let report = "";
  for (const n of nets) {
    const sec = n.security_level ? secLabel(n.security_level) : t("savedwifi.unknown_sec");
    const auth = n.auth ? `${n.auth} · ${sec}` : sec;
    box.append(cardRow(n.ssid, auth));
    report += `${n.ssid}: ${auth}\n`;
  }
  diagAdd("Redes guardadas", report);
}

export async function showSpoolerStatus(): Promise<void> {
  const box = $("#spooler-out") as HTMLDivElement;

  const cached = getCached<SpoolerStatus>("spooler");
  if (cached) {
    renderSpoolerStatus(box, cached);
    showToast("info", t("toast.spooler_cached"));
    return;
  }

  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const st = await deduped("spooler", () => invoke<SpoolerStatus>("spooler_status"));
    setCache("spooler", st);
    renderSpoolerStatus(box, st);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
  } finally {
    hideProgress();
  }
}

function renderSpoolerStatus(box: HTMLDivElement, st: SpoolerStatus): void {
  box.innerHTML = "";
  const label =
    st.status === "risk"
      ? t("spooler.running_risk")
      : st.status === "ok"
        ? t("spooler.stopped_ok")
        : t("spooler.unknown");
  box.append(cardRow(t("spooler.label"), label));
  diagAdd("Spooler", `${t("spooler.label")}: ${label}\n`);
}

export async function sendWol(): Promise<void> {
  const input = $("#in-wol-mac") as HTMLInputElement;
  const ipInput = $("#in-wol-ip") as HTMLInputElement;
  const box = $("#wol-out") as HTMLDivElement;
  const mac = input.value.trim();
  if (!mac) {
    showToast("error", t("wol.mac_empty"));
    return;
  }
  const targetIp = ipInput.value.trim();
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const r = await invoke<WolResult>("wol_send", {
      macAddress: mac,
      ...(targetIp ? { targetIp } : {}),
    });
    box.append(cardRow(t("wol.sent_to"), `${r.mac} · ${r.target}`));
    appendLog("success", tf("wol.sent", { mac: r.mac }));
    showToast("success", tf("wol.sent", { mac: r.mac }));
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    hideProgress();
  }
}

export async function showWifiPassword(): Promise<void> {
  const box = $("#wifi-password-out") as HTMLDivElement;
  const btn = $("#btn-wifi-pwd") as HTMLButtonElement;
  box.innerHTML = "";
  box.append(spinnerEl());
  setBtnBusy(btn, true);
  try {
    const res = await invoke<WifiPassword>("get_wifi_password");
    box.innerHTML = "";
    box.append(cardRow(t("row.ssid"), res.ssid));
    if (res.password === null) {
      box.append(cardRow(t("row.password"), t("row.open")));
      appendLog("info", tf("log.wifi_open", { ssid: res.ssid }));
      return;
    }
    const row = document.createElement("div");
    row.className = "flex items-center gap-2 rounded-lg bg-slate-900/50 px-3 py-2 text-xs";
    const label = document.createElement("span");
    label.className = "shrink-0 text-slate-500";
    label.textContent = t("row.password");
    const pwdWrap = document.createElement("div");
    pwdWrap.className = "flex flex-1 items-center justify-end gap-2";
    const pwdEl = document.createElement("span");
    pwdEl.className = "break-all font-mono text-slate-200";
    pwdEl.textContent = "••••••••";
    let revealed = false;
    const toggle = document.createElement("button");
    toggle.className = "rounded border border-slate-700 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-800 transition";
    toggle.textContent = t("pwd.show");
    toggle.addEventListener("click", () => {
      revealed = !revealed;
      pwdEl.textContent = revealed ? (res.password as string) : "••••••••";
      toggle.textContent = revealed ? t("pwd.hide") : t("pwd.show");
      if (revealed) appendLog("warn", t("log.wifi_pwd_shown"));
    });
    const copy = document.createElement("button");
    copy.className = "rounded bg-cyan-600 px-2 py-1 text-[11px] font-medium text-white hover:bg-cyan-500 transition";
    copy.textContent = t("btn.copy");
    copy.addEventListener("click", () => {
      void (async () => {
        const pwd = res.password as string;
        try {
          await navigator.clipboard.writeText(pwd);
          appendLog("success", tf("log.wifi_pwd_copied", { ssid: res.ssid }));
          showToast("success", t("toast.pwd_copied"));
          copy.textContent = t("pwd.copied");
          setTimeout(() => (copy.textContent = t("btn.copy")), 1500);
        } catch {
          const ta = document.createElement("textarea");
          ta.value = pwd;
          ta.style.position = "fixed";
          ta.style.opacity = "0";
          document.body.appendChild(ta);
          ta.select();
          try {
            document.execCommand("copy");
            appendLog("success", tf("log.wifi_pwd_copied", { ssid: res.ssid }));
            showToast("success", t("toast.pwd_copied"));
          } catch {
            appendLog("error", t("log.wifi_pwd_copy_fail"));
            showToast("error", t("toast.copy_fail"));
          }
          ta.remove();
        }
      })();
    });
    pwdWrap.append(pwdEl, toggle, copy);
    row.append(label, pwdWrap);
    box.append(row);
    appendLog("success", tf("log.wifi_pwd_ok", { ssid: res.ssid }));
  } catch (e) {
    box.innerHTML = "";
    const msg = String(e);
    box.append(cardRow(t("row.error"), msg));
    appendLog("error", msg);
  } finally {
    setBtnBusy(btn, false);
  }
}

export const doPingMonitor = debounce(async function doPingMonitorInner(): Promise<void> {
  const btn = $("#btn-ping-monitor") as HTMLButtonElement;
  const box = $("#ping-monitor-out") as HTMLDivElement;
  const host = hostValue("#in-ping-host");
  const samplesSel = $("#in-ping-samples") as HTMLSelectElement;
  const samples = Number.parseInt(samplesSel.value || "5", 10) || 5;
  setBtnBusy(btn, true);
  box.innerHTML = "";
  box.append(spinnerEl());
  showProgress();
  try {
    const r = await invoke<PingMonitorResult>("ping_monitor", { host, samples });
    box.innerHTML = "";
    const verdict =
      r.status === "risk"
        ? t("pingmon.verdict_risk")
        : r.status === "degraded"
          ? t("pingmon.verdict_degraded")
          : r.status === "unknown"
            ? t("pingmon.verdict_unknown")
            : t("pingmon.verdict_ok");
    box.append(cardRow(t("pingmon.verdict"), verdict));
    box.append(cardRow(t("pingmon.loss"), `${r.loss_pct}% (${r.samples - r.ok_samples}/${r.samples})`));
    if (r.avg_ms != null) {
      box.append(cardRow(t("pingmon.avg"), `${r.avg_ms} ms`));
      box.append(cardRow(t("pingmon.range"), `${r.min_ms} – ${r.max_ms} ms`));
    }
    appendLog("info", tf("pingmon.done", { host: r.host, verdict }));
    diagAdd("Ping monitor", `${r.host}: ${verdict} loss=${r.loss_pct}% avg=${r.avg_ms ?? "-"}ms\n`);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    appendLog("error", String(e));
    showToast("error", String(e));
  } finally {
    setBtnBusy(btn, false);
    hideProgress();
  }
}, 300);

export const doPing = debounce(async function doPingInner(): Promise<void> {
  const btn = $("#btn-ping") as HTMLButtonElement;
  const box = $("#ping-out") as HTMLDivElement;
  const host = hostValue("#in-ping-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", tf("log.needs_net", { what: tf("log.needs_net_ping", { host }) }));
  }
  setBtnBusy(btn, true);
  box.innerHTML = "";
  box.append(spinnerEl());
  try {
    const r = await invoke<PingResult>("ping_host", { host });
    box.innerHTML = "";
    const received = r.packets_received ?? 0;
    box.append(cardRow(t("row.received"), `${received} / 4`));
    if (r.avg_ms != null) box.append(cardRow(t("row.avg"), `${r.avg_ms.toFixed(1)} ms`));
    if (received === 0) {
      const noNet = !navigator.onLine && !isLocalHost(host);
      box.append(cardRow(t("row.status"), noNet ? t("row.no_reply_offline") : t("row.no_reply")));
    }
    diagAdd(`Ping ${host}`, `Recibidos: ${received}/4${r.avg_ms != null ? ` · Latencia media: ${r.avg_ms.toFixed(1)} ms` : ""}`);
  } catch (e) {
    box.innerHTML = "";
    box.append(cardRow(t("row.error"), String(e)));
    diagAdd(`Ping ${host}`, `Error: ${e}`);
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);

export const doTrace = debounce(async function doTraceInner(): Promise<void> {
  const btn = $("#btn-trace") as HTMLButtonElement;
  const host = hostValue("#in-trace-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", tf("log.needs_net", { what: tf("log.needs_net_trace", { host }) }));
  }
  setBtnBusy(btn, true);
  try {
    const output = await invoke<string>("trace_route", { host });
    // La ruta completa va al informe exportable: es lo que el ISP pide
    // para diagnosticar "no llego a X" (20 saltos, -d sin resolve).
    diagAdd(`Trace ${host}`, `${output}\n`);
    appendLog("success", t("log.trace_done"));
  } catch (e) {
    const msg = String(e);
    if (!navigator.onLine && !isLocalHost(host) && !msg.toLowerCase().includes("sin conexión")) {
      appendLog("warn", t("log.trace_offline_hint"));
    }
    appendLog("error", msg);
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);

export const doNslookup = debounce(async function doNslookupInner(): Promise<void> {
  const btn = $("#btn-nslookup") as HTMLButtonElement;
  const host = hostValue("#in-nslookup-host");
  if (!navigator.onLine && !isLocalHost(host)) {
    appendLog("warn", tf("log.needs_net", { what: tf("log.needs_net_dns", { host }) }));
  }
  setBtnBusy(btn, true);
  try {
    const output = await invoke<string>("dns_lookup", { host });
    // La resolucion (A/AAAA/CNAME + servidor autoritativo) va al informe:
    // es el otro medio punto del triage de conectividad con el ISP.
    diagAdd(`DNS ${host}`, `${output}\n`);
  } catch (e) {
    appendLog("error", String(e));
  } finally {
    setBtnBusy(btn, false);
  }
}, 300);
