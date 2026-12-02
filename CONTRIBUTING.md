# Contributing to NetFix

Thanks for your interest! NetFix is a small, focused tool — PRs that keep it that way are very welcome.

## Ways to contribute

- **Bug reports** — open an issue with your OS version, NetFix version and console output (the in-app console is copyable with `Ctrl+Shift+C`)
- **Feature proposals** — open an issue first for anything bigger than a bugfix; big PRs without prior discussion may be declined
- **Code** — see the workflow below
- **Translations** — the UI is currently Spanish; an i18n pass is planned, coordinate first

## Development workflow

```bash
# Prereqs: Node ≥ 18, pnpm ≥ 9, Rust stable, platform deps (see README.es.md)
pnpm install
pnpm run tauri dev          # hot-reload development

# Before submitting:
cd src-tauri && cargo test # unit tests
pnpm run build              # tsc + vite, zero errors
pnpm run tauri build        # full release build compiles
```

## Code guidelines

- **Rust**: no `unwrap()` on fallible paths reachable from user input; errors are `String` messages in Spanish shown to the user (keep them actionable)
- **OS commands**: never build command lines by string concatenation with user input — pass arguments as vectors (`Command::new(bin).args([...])`); validate hosts/process names first (see `validate_host` / `validate_proc_name`)
- **Windows scripts**: temp `.ps1` files must be written as UTF-16LE with BOM (PowerShell 5.1 requirement) — see `write_ps1` helpers
- **Frontend**: plain TypeScript, no frameworks; keep DOM building in `main.ts` helpers (`cardRow`, etc.)
- **Platform checks**: gate OS-specific code behind `RunningOs::detect()` match arms; add Linux fallbacks where a tool may be missing (`traceroute`→`tracepath` pattern)

## Commit style

Short imperative subject, e.g. `monitor: per-app rx/tx deltas on macOS`. One logical change per commit.

## Reporting security issues

See [SECURITY.md](SECURITY.md) — please do not open public issues for vulnerabilities.

## License

By contributing you agree your contributions are licensed under the MIT license.
