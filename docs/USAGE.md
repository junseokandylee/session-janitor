# session-janitor Usage Guide

Complete reference for installing, configuring, and using **session-janitor** via both the GUI and CLI.

---

## 1. Installation Options

### Option A — One-Click Windows Installer (Recommended)
1. Download `session-janitor-v1.2.0-windows-x64-setup.exe` (Intel/AMD) or `session-janitor-v1.2.0-windows-arm64-setup.exe` (Windows 11 ARM64 / Snapdragon) from [GitHub Releases](https://github.com/junseokandylee/session-janitor/releases).
2. Double-click the file (no Administrator privileges required).
3. It installs to `%LOCALAPPDATA%\Programs\session-janitor\session-janitor.exe`, creates a **Start Menu** shortcut, and registers under **Windows Settings → Apps → Installed apps** for clean one-click uninstallation.

### Option B — Portable ZIP (No Installation)
1. Download `session-janitor-v1.2.0-windows-x64-portable.zip` (x64) or `session-janitor-v1.2.0-windows-arm64-portable.zip` (ARM64) from [GitHub Releases](https://github.com/junseokandylee/session-janitor/releases).
2. Extract anywhere and double-click `session-janitor.exe`.
3. You can still install to the Start Menu later from **Settings → Install**, or keep using it completely portably.

### Option C — Command-Line Self-Install / Uninstall
```powershell
# Install silently
.\session-janitor.exe --install --yes

# Uninstall with confirmation dialog (run from installed location!)
& "$env:LOCALAPPDATA\Programs\session-janitor\session-janitor.exe" --uninstall

# Silent uninstall
& "$env:LOCALAPPDATA\Programs\session-janitor\session-janitor.exe" --uninstall --yes
```

> **Note:** Uninstalling never deletes your AI tool sessions (`~/.claude`, `~/.codex`, etc.) or your `config.json`.

---

## 2. GUI Walkthrough

### System Tray Behavior
- **Left-click tray icon**: Opens the main window to the **Cleanup List** tab (auto-rescans if the last scan is older than 5 minutes).
- **Right-click tray icon**: Opens the context menu (**Open Cleanup List**, **Settings**, **Scan Now**, **Quit**).
- **Closing the window (`×`)**: Minimizes to the system tray so scheduled daily scans keep running silently in the background. Use **Quit** from the tray menu to exit completely.

### Tab 1: Cleanup List (`정리 목록`)
1. **Summary Cards**:
   - **Total Reclaimable**: Total size and item count, with a proportional color bar by tool (hover to see per-tool breakdown).
   - **Safe Cleanup Recommended**: Click **Select Safe Items (`안전 항목 선택`)** to automatically select pushed clean repos, whitelisted caches, and stale conversation logs while skipping every unpushed/dirty repo.
   - **Attention (Unpushed / Modified)**: Click **View List (`목록 보기`)** to inspect workspaces that have unpushed commits, uncommitted edits, or no remote backup.
2. **Filter & Sort**:
   - **Pivot tabs**: `All`, `Safe`, `Sessions`, `Cache`, `Attention`.
   - **Tool dropdown & Search box**: Filter by specific tool or match name/path.
   - **Clickable column headers**: Click `Name`, `Idle`, `Git Status`, or `Size` to sort ascending/descending (`▲`/`▼`).
3. **Row Actions**:
   - Click a row or checkbox to select it and preview its full path (plus Git remote URL) in the bottom location bar.
   - Click the **Pin** icon to permanently protect an item from lists, deletion, and auto-clean.
   - Click the **Folder** icon to open the folder (or reveal the file) in Windows File Explorer.
4. **Deletion & Safety Confirmation**:
   - If any selected item has unpushed/uncommitted Git changes, both the bottom bar and confirmation dialog display a warning and a one-click **Exclude risky items** button.
   - Enable **Use Recycle Bin** in Settings to make deletions recoverable.

### Tab 2: Supported Tools (`지원 도구`)
- Filter by category (`All`, `CLI`, `Desktop`, `IDE`, `Ext`), hide undetected tools, toggle individual tools on/off, or click **View Items** to jump directly to that tool's entries.
- Hovering a tool name reveals all discovered session roots and `PATH` / Registry / Store detection hints.

### Tab 3: Settings (`설정`)
- **Appearance**: Switch between `Use Windows system setting` (default), `Light`, or `Dark`.
- **Scan Threshold & Schedule**: Pick a preset (`7d`, `14d`, `30d`, `60d`, `90d`) or custom days (`1–365`), and choose the daily background scan hour (`0–23`, default `4:00 AM`).
- **Deletion & Safety**: Toggle Recycle Bin, Cache cleanup, offline Git push check, and Start with Windows (`--background`).
- **Auto-Clean & Notifications**: Opt in to automatic deletion of strictly safe sessions after scheduled scans, optionally include non-git `.jsonl` logs, and toggle Windows balloon notifications.
- **Cleanup History**: View cumulative reclaimed space and recent cleanups, or open `history.jsonl` in Notepad.
- **Custom Folders**: Add arbitrary folders (leave pattern blank for direct children, or enter `*.jsonl` / `*.log` for recursive extension matching).

---

## 3. CLI Reference

| Command | Description |
|---|---|
| `session-janitor.exe` | Launch GUI + system tray |
| `session-janitor.exe --background` | Launch hidden in system tray only (used by Windows autostart) |
| `session-janitor.exe --tab <sessions\|tools\|settings>` | Open GUI directly to a specific tab |
| `session-janitor.exe --theme <system\|light\|dark>` | Temporarily override UI theme for this launch |
| `session-janitor.exe --scan [--days N]` | Run headless scan and print human-readable summary |
| `session-janitor.exe --scan [--days N] --json` | Run headless scan and output structured JSON |
| `session-janitor.exe --install [--yes]` | Self-install to `%LOCALAPPDATA%\Programs\session-janitor` |
| `session-janitor.exe --uninstall [--yes]` | Uninstall app, Start Menu shortcut, and registry entries |
| `session-janitor.exe --version` | Print version (`session-janitor 1.2.0`) |

> **PowerShell tip:** Because `session-janitor.exe` uses the Windows GUI subsystem (to avoid flashing a console window when launched from the Start Menu), pipe CLI output to view it in PowerShell:
> ```powershell
> .\session-janitor.exe --scan --days 30 | Out-String
> $data = (.\session-janitor.exe --scan --days 30 --json | Out-String) | ConvertFrom-Json
> ```

---

## 4. Configuration & History Files

- **Config**: `%APPDATA%\session-janitor\config.json`
- **Audit Log**: `%APPDATA%\session-janitor\history.jsonl`

Example `config.json`:
```json
{
  "days": 30,
  "hour": 4,
  "include_caches": true,
  "git_check": true,
  "use_trash": true,
  "autostart": false,
  "disabled_tools": [],
  "custom_sources": [
    {
      "name": "My Agent Logs",
      "path": "D:\\Work\\agent-sessions",
      "pattern": "*.jsonl",
      "enabled": true
    }
  ],
  "first_run_done": true,
  "auto_clean": false,
  "auto_clean_files": false,
  "scheduled_notify": true,
  "protected_ids": [],
  "theme_mode": "system"
}
```

### Environment Variables
- `SESSION_JANITOR_HOME`: Optional sandbox root directory for isolated testing (overrides home/AppData/config paths without touching real user data).
- Standard tool overrides automatically recognized during discovery: `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `ZCODE_HOME`, `OPENCODE_DATA_DIR`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `GEMINI_CLI_HOME`, `ANTIGRAVITY_HOME`, `DEEPSEEK_HOME`, `VSCODE_PORTABLE`, `CURSOR_PORTABLE`, `WINDSURF_PORTABLE`, `TRAE_PORTABLE`.
