# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| latest release (0.2.x+) | ✓ |
| older | ✗ — please update |

## Reporting a vulnerability

NetFix is a local-only tool: it makes no network requests, ships no telemetry and runs only OS commands on your machine.

If you find a security issue (e.g. command injection through user inputs, privilege escalation beyond the intended UAC/pkexec prompts, or unsafe file handling of browser databases):

1. **Do not open a public issue**
2. Use GitHub's private vulnerability reporting: *Security → Report a vulnerability* on the repo
3. Include: affected version, OS, steps to reproduce, expected vs actual behavior

You'll get a response within 72 hours. Fixes are released as patch versions and credited (unless you prefer anonymity).

## Security design notes

- User-supplied hosts are validated against flag injection before reaching `ping`/`traceroute`/`nslookup` (see `validate_host`)
- Process names for QoS are sanitized (`validate_proc_name`)
- Browser SQLite databases are read from temporary copies (never opened write-mode, never locked)
- Elevation is requested per-command via the OS-native prompt (UAC / osascript / polkit) — the app never asks for or stores credentials
