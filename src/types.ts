/** Shared domain types (Tauri commands + UI state). No DOM, no imports. */

export type Action = "renew_ip" | "flush_dns" | "deep_reset";
export type LogLevel = "info" | "cmd" | "out" | "success" | "error" | "warn";
export type TabId = "actions" | "diag" | "monitor" | "history" | "qos" | "shield";

export interface Summary { action: string; ok: boolean; steps_ok: number; steps_failed: number; elapsed_ms: number; }
export interface LogEvent { level: LogLevel; message: string; }
export interface OsInfo { name: string; detail: string; hostname: string; }
export interface NetInterface { name: string; mac: string | null; ipv4: string[]; gateway: string[]; dns: string[]; }
export interface NetworkInfo { os: string; interfaces: NetInterface[]; }
export interface DiskHealth { name: string; media: string | null; status: "ok" | "warning" | "failing" | "unknown" | "unsupported"; size_gb: number | null; }
export interface BatteryHealth { present: boolean; status: "ok" | "degraded" | "critical" | "unknown"; health_percent: number | null; cycle_count: number | null; design_capacity: number | null; full_capacity: number | null; }
export interface StartupItem { name: string; source: "hkcu_run" | "hklm_run" | "launch_agent_user" | "launch_agent_system" | "launch_daemon"; detail: string; }
export interface PostureCheck { id: string; status: "ok" | "risk" | "unknown"; }
export interface SystemUptime { uptime_seconds: number | null; reboot_pending: boolean | null; }
export interface HostsEntry { ip: string; hostname: string; status: "ok" | "risk" | "local_block"; }
export interface ArpCheck { id: "duplicate_ip" | "mac_fanout" | "gateway_arp"; status: "ok" | "risk" | "unknown"; detail: string; }
export interface WolResult { mac: string; target_ip: string; packet_bytes: number; target: string; }
export interface SpoolerStatus { running: boolean; status: "risk" | "ok" | "unknown"; detail: string; }
export interface SavedNetwork { ssid: string; auth: string | null; security_level: string | null; }
export interface SpeedResult { mbps: number; bytes_per_sec: number; target: string; upload_mbps: number | null; latency_ms: number | null; jitter_ms: number | null; }
export interface BufferbloatResult { host: string; baseline_avg_ms: number | null; loaded_avg_ms: number | null; increase_ms: number | null; increase_pct: number | null; grade: "A" | "B" | "C" | "D" | "unknown"; load_mbps: number | null; }
export interface PingMonitorResult { host: string; samples: number; ok_samples: number; loss_pct: number; avg_ms: number | null; min_ms: number | null; max_ms: number | null; status: "ok" | "degraded" | "risk" | "unknown"; }
export interface WifiInfo { connected: boolean; ssid: string | null; bssid: string | null; signal_percent: number | null; signal_dbm: number | null; channel: string | null; band: string | null; radio_type: string | null; wifi_generation: string | null; auth: string | null; security_level: string | null; tx_rate_mbps: number | null; rx_rate_mbps: number | null; }
export interface WifiPassword { ssid: string; password: string | null; }
export interface WifiAp { ssid: string; bssid: string; signal: number; channel: number; band: string; auth: string; }
export interface WifiScan { aps: WifiAp[]; current_ssid: string | null; current_channel: number | null; best_channel: number | null; note: string; }
export interface PingResult { output: string; packets_received: number | null; avg_ms: number | null; }
export interface AppTraffic { pid: number; name: string; connections: number; remote: string; rx: number; tx: number; }
export interface TrafficSnapshot { apps: AppTraffic[]; total_rx: number; total_tx: number; timestamp_ms: number; }
export interface DnsEntry { name: string; record_type: string; value: string; }
export interface BrowserInfo { id: string; label: string; path: string; }
export interface BrowserEntry { name: string; url: string; title: string; last_visit: string | null; }
export interface QosResult { os: string; message: string; needs_restart: boolean; }
export interface UpdateInfo { current: string; latest: string; update_available: boolean; dev_build_ahead?: boolean; url: string; }
export interface DeviceInfo { ip: string; mac: string; vendor: string; }
export interface DnsProfile { id: string; label_es: string; label_en: string; servers: string[]; doh: string | null; }
export interface RouterStatus { gateway: string; model: string; latency_ms: number | null; }
export interface PortMapping { external_port: number; protocol: string; internal_ip: string; internal_port: number; description: string; }
export interface FritzInfo { detected: boolean; model: string; firmware: string; ip: string; }
export interface WifiConfig { ssid: string; channel: string; encryption: string; hidden: boolean; }
export interface RouterAdminResult { ok: boolean; message: string; }
