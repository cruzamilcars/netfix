<div align="center">

# 🔧 NetFix

**Stop googling "how to fix my internet". Diagnose, repair and monitor your network from one native app.**

Renew your IP, flush DNS, deep-reset Winsock, watch per-app traffic live, inspect browser history and prioritize game traffic — without memorizing a single `netsh` command.

[![Release](https://img.shields.io/github/v/release/cruzamilcars/netfix?style=flat-square&label=%E2%AC%87%EF%B8%8F%20latest)](https://github.com/cruzamilcars/netfix/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/cruzamilcars/netfix/total?style=flat-square&label=%F0%9F%93%A6%20downloads)](https://github.com/cruzamilcars/netfix/releases)
[![License](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue?style=flat-square)](#platform-support)
[![Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%202-orange?style=flat-square)](https://tauri.app)
[![Tests](https://img.shields.io/badge/tests-113%20rust%20%2B%2027%20vitest-brightgreen?style=flat-square)](src-tauri/src/savedwifi.rs)

![NetFix demo — network diagnostics, live traffic monitor, history and QoS](docs/demo.gif)

<details>
<summary>Screenshot (static)</summary>

![NetFix screenshot](docs/screenshot.png)

</details>

</div>

---

## Why NetFix?

Every IT person and gamer knows this ritual: open 6 browser tabs, run `ipconfig /release`, `ipconfig /renew`, `netsh winsock reset`, `netstat -ano`, cross-reference PIDs in Task Manager, paste `tracert` output into Notepad…

**NetFix replaces that ritual with buttons** — and adds things those commands can't do alone:

| | Manual commands | Wireshark | NetFix |
|---|---|---|---|
| Fix broken connectivity (IP/DNS/Winsock) | ✓ but memorize 10+ commands | ✗ | ✓ one click, auto-elevated |
| See **which app** is using the network | `netstat -bno` (admin) + Task Manager | ✓ steep learning curve | ✓ live table, kill button |
| Read browser history from local DBs | manual SQLite spelunking | ✗ | ✓ Chrome/Edge/Brave/Opera(+GX)/Arc/Zen/Firefox/Safari |
| Prioritize an app's traffic (QoS/DSCP) | GPO editor or `tc` black magic | ✗ | ✓ one input + button |
| Install size | — | 100+ MB | **~6 MB portable exe** |
| Sends data anywhere | — | — | **No. 100% local, MIT** |

## Quick Win — 30 seconds

1. **Download** [`netfix.exe`](https://github.com/cruzamilcars/netfix/releases/latest) (portable, ~6 MB — no installer needed) or the NSIS/MSI setup
2. **Run it.** Windows SmartScreen may ask → *More info → Run anyway* (unsigned open-source build)
3. **Click a button.** Broken Wi-Fi? Hit *Deep Reset*. Laggy game? Open *Prioridad*, type the process name, apply.

That's it. Admin elevation (UAC / osascript / polkit) is requested automatically only when an action needs it.

## What's inside

| Tab | What it does |
|---|---|
| **Actions** | Renew IP · Flush DNS · Deep reset (Winsock + TCP/IP) — with per-OS command plans |
| **Diagnostics** | Active interfaces (IP/gateway/DNS/MAC), ping with latency stats, **live-streaming traceroute**, DNS lookup — with Linux fallbacks (`tracepath`, `host`, `getent`) |
| **Monitor** | Per-app connections + remote endpoints, interface Rx/Tx totals with **live speed (↓/↑ per second)**, kill any process from the table |
| **History** | System DNS cache + local history of Chrome, Edge, Brave, Opera, Opera GX, Arc, Zen, Chromium, Vivaldi, Firefox and Safari (read-only copy → works even while the browser is open), filter, export to CSV, delete |
| **Priority** | QoS per app: DSCP 46 policy via native `New-NetQosPolicy` (Windows), HTB + cgroup (Linux, experimental) |

Plus: exportable diagnostics report (`.txt`), copyable console (`Ctrl+Shift+C`), tab shortcuts (`Ctrl+1..5`), sortable monitor columns, window size/position remembered, single-instance.

## How it's built

- **Rust backend** (Tauri 2) — no Electron, no bundled browser, ~6 MB binary
- **Zero runtime dependencies for users** — everything calls native OS tools (`ipconfig`, `netsh`, `nmcli`, `nettop`, `ss`, `tc`) or reads local SQLite with `rusqlite`
- **Per-OS elevation** done right: UAC via temp script (Windows), `osascript` with admin privileges (macOS), `pkexec` with absolute paths (Linux)
- **113 Rust unit tests** covering language-independent ping parsing (works on Windows in any locale), host validation (anti flag-injection), WebKit/Firefox/Safari epoch conversions, Wi-Fi parsing (netsh/airport/iw) plus Wi-Fi generation mapping (Wi-Fi 7/8) and security-level assessment, disk S.M.A.R.T. parsing (Get-PhysicalDisk JSON / diskutil ES+EN), battery health parsing (WMI CIM JSON / system_profiler), startup auto-start parsing (reg query Run keys / launchd plists), effective DNS parsing (netsh ES+EN / scutil / resolvectl+resolv.conf), security posture parsing (Get-NetFirewallProfile / Get-MpComputerStatus / registry / socketfilterfw / csrutil), console-output decoding (CP-850/UTF-16 BOM/UTF-8), QoS process-name validation and version comparison - plus **27 Vitest frontend tests** (format/net/async utils, ES/EN dictionary parity, DOM tab regression)
- **Manual release gauntlet**: CI workflows are disabled (org billing lock). Every release is validated locally — `npx tsc --noEmit` + `npx vitest run` (27) + `cargo test` (19) — then built, installed and smoke-tested before `gh release create`. Re-enable from `.github/workflows/` if the account situation changes.
- **ES/EN language toggle** in the header (persisted, auto-detected from the browser locale); console log stream stays in Spanish for now
- Frontend: TypeScript + Tailwind CSS 4 + Vite. Events stream traceroute lines and monitor snapshots to the UI in real time

```text
netfix/
├── index.html + src/          # Tabbed UI (5 views) + logic
└── src-tauri/src/
    ├── net_ops.rs             # OS detection, command plans, elevation runners
    ├── diag.rs                # Network state, ping, streaming traceroute, DNS
    ├── monitor.rs             # Live traffic snapshots (persistent PS on Windows)
    ├── history.rs             # DNS cache + browser SQLite history
    └── qos.rs                 # NetQosPolicy (Win) / tc+cgroups (Linux)
```

## Platform support

| Feature | Windows | macOS | Linux |
|---|---|---|---|
| Actions (IP/DNS/reset) | ✓ | ✓ | ✓ |
| Diagnostics | ✓ | ✓ | ✓ (with fallbacks) |
| Monitor | ✓ | ✓ (per-app bytes) | ✓ |
| History | ✓ Chromium+Firefox | ✓ +Safari | ✓ Chromium+Firefox |
| QoS | ✓ DSCP 46 | ✗ [not natively possible](README.es.md#limitaciones-conocidas) | ⚠ experimental (cgroup v1; on cgroup v2 only base qdisc, no per-process classify) |

## Build from source

```bash
# Prereqs: Node ≥ 18, pnpm ≥ 9, Rust, platform deps (see README.es.md for the full table)
pnpm install
pnpm run tauri dev      # develop with hot reload
pnpm run tauri build    # produce installers + portable binary
```

Run the test suite:

```bash
pnpm test                    # Vitest frontend tests
cd src-tauri && cargo test  # Rust unit tests
```

## Privacy & security

- **No telemetry, no analytics, no network calls** — the app only *reads* your system and runs local commands. You can verify it: the whole codebase is here.
- Host inputs are validated against flag injection; process names are sanitized; browser DBs are read from a temp copy (never locks your browser).

## Roadmap

- [ ] macOS binaries via CI (needs Apple hardware — see `.cirrus.yml`, ready to activate)
- [x] Per-app bandwidth on Windows (ETW-based) — v0.4.0, run as admin
- [x] Wi-Fi signal diagnostics (`netsh wlan` / `airport` / `iw`) — v0.3.0
- [ ] Portable Linux AppImage auto-update channel

## Contributing

Issues and PRs welcome! Keep PRs small, run `cargo test` and `pnpm run build` before submitting. See [CHANGELOG.md](CHANGELOG.md) for what changed recently.

## License

MIT — free for personal and commercial use.

---

<div align="center">

**Español:** [README.es.md](README.es.md)

If NetFix saved you a support call or a `netsh` deep-dive, consider giving it a ⭐ — it helps others find it.

</div>
