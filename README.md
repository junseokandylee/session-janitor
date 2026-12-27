<div align="center">

# session-janitor

**A fast, lightweight Windows 11 tray app that discovers and safely cleans stale AI coding-tool sessions and caches — with offline Git push-status verification.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)
[![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64%20%7C%20ARM64-0078D4?style=flat-square)](https://github.com/junseokandylee/session-janitor/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square)](https://www.rust-lang.org/)

[English](README.md) · [한국어](docs/i18n/README.ko.md) · [简体中文](docs/i18n/README.zh-CN.md) · [日本語](docs/i18n/README.ja.md) · [Español](docs/i18n/README.es.md) · [Français](docs/i18n/README.fr.md) · [Deutsch](docs/i18n/README.de.md) · [Português](docs/i18n/README.pt-BR.md) · [Русский](docs/i18n/README.ru.md) · [हिन्दी](docs/i18n/README.hi.md)

</div>

---

## Why session-janitor?

Modern AI coding agents and IDEs (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline, etc.) silently accumulate **gigabytes** of old scratch workspaces, session JSONL logs, and Electron caches on disk. Cleaning them by hand is tedious and risky — deleting a workspace with unpushed Git commits can destroy hours of work.

**session-janitor** runs quietly in your Windows system tray, scans **18+ AI coding tools** (including non-standard `PATH`, Scoop, Chocolatey, Store/MSIX, and portable installs) in **under 0.5 seconds**, checks whether every workspace is safely pushed to GitHub **completely offline**, and lets you reclaim gigabytes in two clicks.

---

## Screenshots

### Cleanup Dashboard (Windows 11 Light Mode & Dark Mode)
Automatically follows your Windows Light/Dark theme and system accent color at native Per-Monitor V2 HiDPI resolution.

| Light Mode | Dark Mode |
|---|---|
| ![Cleanup List Light](docs/screenshots/sessions-light.png) | ![Cleanup List Dark](docs/screenshots/sessions-dark.png) |

### Supported Tools & Windows 11 Settings
| Supported Tools (Per-Tool Toggle) | Settings & Schedule |
|---|---|
| ![Supported Tools](docs/screenshots/tools-light.png) | ![Settings](docs/screenshots/settings-light.png) |

---

## Key Features

- **18+ Built-in AI Tools + Custom Folders**: Supports CLI agents, Desktop apps, AI IDEs, and VS Code extensions, plus arbitrary user-defined folders (`*.jsonl`, child folders, etc.).
- **5-Layer Non-Standard Discovery**: Automatically detects tools installed in non-default paths via `PATH` + Scoop `.shim`, environment variables (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Windows Registry (`Uninstall` & `App Paths`), MSIX/Store `Packages\*\LocalCache`, and portable IDE `data\user-data`.
- **Offline 2-Tier Git Push Verification**: Checks `.git` refs locally (no GitHub login or network required) plus `git status`/`rev-list` to show `✓ Pushed`, `↑N Unpushed`, `⇅ Diverged`, `Uncommitted N`, or `No Remote` badges — aggregating up to 8 nested repos (depth 2) by worst-case risk.
- **One-Click Safe Selection**: The **Select Safe Items** button picks pushed clean repos, whitelisted caches, and stale logs while automatically excluding every unpushed or dirty workspace.
- **Blazing Fast (~0.3s)**: Parallel bounded worker pools + `measure_if_stale()` early short-circuiting immediately skips active multi-GB workspaces (`node_modules`, `target`).
- **Safety First**:
  - Never deletes tool indexes/databases (`session_index.jsonl`, `db.sqlite`).
  - Desktop caches use a strict **whitelist** — conversation data (`Local Storage`, `IndexedDB`, auth tokens) is never touched.
  - Pin (`📌`) important sessions to protect them permanently.
  - Optional Windows **Recycle Bin** mode + permanent `history.jsonl` audit trail.
  - Opt-in **Safe Auto-Clean** after daily scheduled scans (disabled by default; strictly excludes risky repos, non-git folders, caches, and pinned items).
- **Single-Binary Portable & Self-Installer**: Runs standalone with zero dependencies, or installs to `%LOCALAPPDATA%\Programs\session-janitor` with Start Menu shortcut & Add/Remove Programs registration (no admin required).
- **Headless CLI Mode**: Scriptable `--scan --days N --json` for automation and verification.

---

## How It Works

```mermaid
flowchart LR
    A["1. DiscoveryIndex<br/>PATH · Env · Registry · MSIX · Portable"] --> B["2. Parallel Collector<br/>Children · FilesExt · WholeDir"]
    B --> C["3. Early Short-Circuit<br/>Skip active dirs on 1st fresh file"]
    C --> D["4. Offline Git Check<br/>Tier 1: .git files · Tier 2: git CLI"]
    D --> E["5. Safe Cleanup<br/>GUI / Recycle Bin / Auto-Clean"]
    E --> F["6. Audit Log<br/>history.jsonl"]
```

1. **Discovery**: Builds an in-memory index across `PATH`, Scoop shims, env overrides, Windows Registry, and MSIX packages without spawning slow discovery processes.
2. **Stale Detection**: Traverses each source in parallel (`2–6` threads). For session folders, traversal aborts on the very first file modified within your threshold (default **30 days**), skipping active projects in milliseconds.
3. **Offline Git Check**:
   - **Tier 1** parses `.git/HEAD`, loose refs, `packed-refs`, and `.git/config` directly.
   - **Tier 2** refines commit counts (`rev-list --left-right --count`) and uncommitted files (`status --porcelain`) with `safe.directory=*`, `--no-optional-locks`, timeouts, and `CREATE_NO_WINDOW`.
4. **Action & Audit**: Selected items are moved to the Recycle Bin (or deleted after confirmation), and every deletion is recorded to `%APPDATA%\session-janitor\history.jsonl`.

For deep technical details, read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

---

## Supported Tools

| Category | Tools |
|---|---|
| **CLI Agents** | Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Antigravity CLI, DeepSeek |
| **Desktop Apps** | Claude Desktop, ChatGPT Desktop, Gemini Desktop, Kimi Desktop |
| **AI IDEs** | VS Code (incl. Insiders, VSCodium & Portable), Cursor, Windsurf, Trae |
| **Extensions** | Cline, Roo Code, Kilo Code (detected across all installed VS Code / Cursor / Windsurf / Trae roots) |
| **Custom** | User-defined folders & glob patterns (`*.jsonl`, etc.) in Settings |

---

## Git Status Badges

| Badge | Meaning |
|---|---|
| `✓ 푸시됨` (Pushed) | Local `HEAD` matches `origin/<branch>` with 0 uncommitted files |
| `↑N 미푸시` (Unpushed) | `N` local commits not yet pushed to remote (includes unborn repos) |
| `⇅ 분기` (Diverged) | Local and remote branches have diverged |
| `커밋 안 됨 N` (Dirty) | `N` uncommitted local file changes |
| `원격 없음` (No Remote) | Repository has no remote — not backed up anywhere |
| `—` | Not a Git repository |

---

## Download & Install

Grab the latest release from **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)**:

| Package | Architecture | File | Best For |
|---|---|---|---|
| **Windows Installer** | x64 (Intel/AMD) | `session-janitor-v1.2.0-windows-x64-setup.exe` | One-click Start Menu & Apps installation (no admin needed) |
| **Portable ZIP** | x64 (Intel/AMD) | `session-janitor-v1.2.0-windows-x64-portable.zip` | Unzip and run anywhere with zero installation |
| **Windows Installer** | ARM64 (Snapdragon) | `session-janitor-v1.2.0-windows-arm64-setup.exe` | Native ARM64 Windows 11 one-click installer (no admin needed) |
| **Portable ZIP** | ARM64 (Snapdragon) | `session-janitor-v1.2.0-windows-arm64-portable.zip` | Native ARM64 Windows 11 portable package |
| **Checksums** | All | `SHA256SUMS.txt` | Verify download integrity |

### Quick Usage
- **Tray Left-Click**: Open the Cleanup List window.
- **Tray Right-Click**: Open Settings, trigger Scan Now, or Quit.
- **Closing the Window**: Hides to the tray so the daily **4:00 AM** scan continues running with near-zero resource usage.

### CLI Usage (PowerShell)
```powershell
# Headless scan summary (default 30 days)
.\session-janitor.exe --scan --days 30 | Out-String

# JSON output for scripts/automation
$report = (.\session-janitor.exe --scan --days 30 --json | Out-String) | ConvertFrom-Json

# Silent user-scope install / uninstall
.\session-janitor.exe --install --yes
& "$env:LOCALAPPDATA\Programs\session-janitor\session-janitor.exe" --uninstall --yes

# Open directly to Settings or force Dark mode
.\session-janitor.exe --tab settings --theme dark
```

See the complete manual in [docs/USAGE.md](docs/USAGE.md).

---

## Build from Source

Requires [Rust](https://rustup.rs/) (stable MSVC toolchain on Windows):

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor

# Build optimized release binary
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1

# Run unit tests
cargo test --release -j 2
```

Binary output: `target\release\session-janitor.exe`

---

## License

MIT License — see [LICENSE](LICENSE).
