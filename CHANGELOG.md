# Changelog

All notable changes to **session-janitor** are documented in this file.

## [1.2.0] - 2026-12-27

### Added
- **Windows 11 Fluent / WinUI 3 Native-Style UI**:
  - Automatic Windows Light/Dark theme & system accent color sync (`HKCU\...\Personalize` & `DWM\AccentColor`), plus manual theme override (`System` / `Light` / `Dark`).
  - Per-Monitor V2 HiDPI awareness (`SetProcessDpiAwarenessContext`) for razor-sharp rendering on 125%–225% displays, paired with `Segoe UI` + `Malgun Gothic` + genuine Bold font faces and pixel-snapped vector icons.
  - Left `NavigationView` sidebar, 3-card dashboard summary with one-click **Select Safe Items**, Pivot quick filter bar (`All`, `Safe`, `Sessions`, `Cache`, `Risky`), clickable Explorer-style sortable ListView headers, WinUI 3 ToggleSwitch, tri-state CheckBox, SearchBox, Flyout ComboBox, inline NumberBox, and `ContentDialog` modals with one-click exclusion of risky unpushed repos.
- **5-Layer Non-Standard Tool Discovery Engine (`DiscoveryIndex`)**:
  - Discovers tools installed via `PATH`, Scoop (`.shim` resolution), Chocolatey, Bun, npm/pnpm, environment variable overrides (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`, etc.), Windows Registry (`Uninstall` + `App Paths`), and MSIX / Microsoft Store virtualized `Packages\*\LocalCache`.
  - Detects VS Code Insiders, VSCodium, portable IDEs, and Cline/Roo/Kilo extensions across all discovered IDE roots.
- **One-Click Self-Installer Release Binary (`*-setup.exe`)**:
  - Launching `session-janitor-v1.2.0-windows-x64-setup.exe` automatically runs an interactive user-scope installer without requiring admin privileges.
- **CLI Launch & Sandbox Flags**:
  - `--tab sessions|tools|settings`, `--theme light|dark`, and `SESSION_JANITOR_HOME` sandbox override for isolated testing.

### Performance & Reliability
- **~33× Faster Scanning (13s → ~0.3s)**:
  - `measure_if_stale()` short-circuits directory walks immediately upon finding any recently modified file, skipping multi-GB active workspaces (`node_modules`, `target`, etc.).
  - Parallelized source collection and Git Tier 2 checks with bounded `std::thread::scope` worker pools (zero new dependencies).
  - Concurrent `stdout` draining + progressive short polling (`2ms→25ms`) + `CREATE_NO_WINDOW` in `gitcheck.rs` to eliminate pipe buffer deadlocks and console window flashes.
  - UI `ViewCache` and cached `history.jsonl` eliminate per-frame disk I/O and redundant sorting.
- Fixed worker `recv_timeout` loop exit on timeout and ensured scheduled auto-clean/notification always waits for the fresh scan to finish.
- Fixed "Oldest first" sort direction and ensured pinning an item immediately removes it from selection.
- Eliminated `Box::leak` in custom source extension parsing.

## [1.1.0] - 2026-12-26

### Added
- 18 AI coding tool definitions (CLI, Desktop, IDE, VS Code Extensions) with per-tool toggle tab.
- 2-tier offline Git push-status verification (`.git` file parsing + `git` CLI dirty/ahead/diverged check).
- Pin/protect sessions, open in Explorer, opt-in safe auto-clean, Windows balloon notifications, `history.jsonl` cleanup log, self-install/uninstall (`--install`/`--uninstall`), and `--scan --json` CLI mode.
