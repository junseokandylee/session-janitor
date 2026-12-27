# Architecture & How session-janitor Works

This document explains the internal design, discovery pipeline, safety model, and performance architecture of **session-janitor**.

## System Overview

```mermaid
flowchart LR
    A["1. DiscoveryIndex<br/>PATH · Env · Registry · MSIX · Portable"] --> B["2. Parallel Collector<br/>Children · FilesExt · WholeDir"]
    B --> C["3. Early Short-Circuit<br/>measure_if_stale()"]
    C --> D["4. 2-Tier Offline Git Check<br/>Tier 1: .git parser · Tier 2: git CLI"]
    D --> E["5. Win11 Fluent UI / CLI / Auto-Clean<br/>ViewCache · Safe Selection · Recycle Bin"]
    E --> F["6. Audit Trail<br/>history.jsonl"]
```

## Module Map (`src/`)

| Module | Responsibility |
|---|---|
| `main.rs` | Per-Monitor V2 HiDPI setup, CLI flag dispatch (`--scan`, `--install`, `--uninstall`, `--background`, `--tab`, `--theme`, `--version`), `*-setup.exe` one-click installer detection, Win32 single-instance mutex, tray icon & `eframe` bootstrap |
| `detect.rs` | 5-layer `DiscoveryIndex` + 18 built-in tool registries + custom folders + parallel bounded-thread collection (`std::thread::scope`) |
| `gitcheck.rs` | Parallel 2-tier offline Git status inspector with `CREATE_NO_WINDOW`, async stdout draining, and budget/timeout protection |
| `model.rs` | Core data types (`SessionEntry`, `GitInfo`, `Shared`, `HistoryRecord`), `measure()` / `measure_if_stale()`, `is_safe_recommended()`, and `history.jsonl` persistence |
| `worker.rs` | Single low-overhead background thread (`janitor-worker`) handling daily scheduled scans, manual rescans (with duplicate coalescing), deletions, safe auto-clean, and notifications |
| `ui.rs` | Windows 11 Fluent / WinUI 3 custom widget suite, live Windows Light/Dark + accent color sync, `ViewCache`, and cached history reader |
| `settings.rs` | `%APPDATA%\session-janitor\config.json` serialization with `#[serde(default)]` forward/backward compatibility |
| `installer.rs` | Zero-dependency self-installer/uninstaller (user-scope `%LOCALAPPDATA%\Programs\session-janitor`, Start Menu `.lnk`, Add/Remove Programs registry, delayed PowerShell self-cleanup) |
| `autostart.rs` | `HKCU\...\Run` auto-start registration (`--background`) |
| `notify.rs` | Async Windows balloon notification helper |
| `icon.rs` | Procedural 64×64 RGBA icon generator (zero external asset files) |

---

## 1. 5-Layer Tool Discovery (`detect.rs`)

Instead of assuming every tool lives in `%USERPROFILE%` or `%APPDATA%`, `DiscoveryIndex::build()` runs once per scan (~3–8 ms, zero subprocesses):

1. **`PATH` & Package Manager Shims**: Scans all `PATH` directories plus common user bin folders (`~/.local/bin`, `~/.bun/bin`, `~/.cargo/bin`, `~/scoop/shims`, `npm`, `pnpm`, Chocolatey) for executables and parses Scoop `.shim` files (`path = ...`) to resolve portable installations.
2. **Environment Variable Overrides**: Honors `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `ZCODE_HOME`, `OPENCODE_DATA_DIR`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `GEMINI_CLI_HOME`, `ANTIGRAVITY_HOME`, `DEEPSEEK_HOME`, `VSCODE_PORTABLE`, `CURSOR_PORTABLE`, `WINDSURF_PORTABLE`, `TRAE_PORTABLE`, etc.
3. **Windows Registry**: Reads `HKCU`/`HKLM`/`WOW6432Node` `Uninstall` (`InstallLocation`, `DisplayIcon`) and `App Paths` using exact stem matching + unambiguous `DisplayName` filters.
4. **MSIX / Microsoft Store Virtualized AppData**: Inspects `%LOCALAPPDATA%\Packages\*\LocalCache\{Roaming,Local}` for packaged desktop apps.
5. **Cross-IDE & Variant Discovery + Deduplication**:
   - Detects VS Code, VS Code Insiders, VSCodium, Cursor, Windsurf, Trae, Scoop persist, and portable `data/user-data`.
   - Scans Cline, Roo Code, and Kilo Code task directories across **all** discovered IDE roots.
   - Deduplicates sources by canonicalized, case-insensitive path so no session is ever double-counted.

---

## 2. Fast Stale Measurement (`measure_if_stale`)

Active coding workspaces frequently contain 100,000+ files inside `node_modules` or `target`. Measuring all of them only to discard the workspace because a file was edited yesterday wastes seconds of I/O.

Because a directory's staleness depends on its **newest** modification time (`max(mtime)`):
- `measure_if_stale(path, cutoff, now)` checks the root `mtime` first and inspects each file's `mtime` during traversal.
- The instant **any** file is newer than `now - cutoff`, traversal aborts immediately and returns `None`.
- Combined with bounded parallel worker pools (`2..=6` threads via `std::thread::scope`), full scans across hundreds of sessions typically complete in **150–400 ms**.

---

## 3. 2-Tier Offline Git Push Verification (`gitcheck.rs`)

For every session directory (up to depth 2, up to 8 nested repositories, skipping `node_modules`/`target`/`.venv`/etc.):

- **Tier 1 (Pure file parsing, zero subprocesses, always runs)**:
  - Resolves `.git` directories and `.git` gitdir pointers (worktrees/submodules).
  - Parses `HEAD`, loose refs, `packed-refs`, and `.git/config` (`[remote "origin"]`).
  - Compares local `HEAD` SHA against `refs/remotes/origin/<branch>`.
  - Treats unborn branches (repos initialized with no commits yet) as unpushed (`Ahead`).
- **Tier 2 (`git` CLI refinement, parallelized with budget & timeouts)**:
  - Runs `git -c safe.directory=* --no-optional-locks rev-list --left-right --count` (10s timeout) to distinguish exact `Ahead` vs `Diverged` vs behind-only `Pushed`.
  - Runs `git -c safe.directory=* --no-optional-locks status --porcelain` (25s timeout) to count uncommitted changes.
  - Uses a dedicated stdout reader thread so large dirty outputs can never fill the OS pipe buffer and deadlock.
  - Sets `CREATE_NO_WINDOW` so background scans never flash terminal windows.
- **Aggregation**: If a session folder contains multiple nested repos, the **worst (most risky)** state is surfaced and dirty file counts are summed.

---

## 4. Safety Guarantees

1. **Indexes & Databases Are Never Deleted**: Tool metadata files such as Codex's `session_index.jsonl` and ZCode's `db.sqlite` are never targeted.
2. **Desktop Cache Whitelist**: For Electron/Chromium apps, only explicitly whitelisted cache subdirectories (`Cache`, `Code Cache`, `GPUCache`, `GrShaderCache`, `Dawn*Cache`, `Service Worker/CacheStorage`, logs, etc.) are ever touched. Conversation stores (`Local Storage`, `IndexedDB`, `Session Storage`, cookies, auth tokens) are strictly excluded.
3. **Whole-Directory Cache Preservation**: Cache entries (`clean_contents = true`) delete only the contents inside the cache directory while preserving the folder itself.
4. **Strict Auto-Clean Eligibility (`auto_clean_ids`)**:
   - Disabled by default (`auto_clean = false`).
   - Only runs after a fresh scheduled scan completes.
   - Excludes all pinned (`📌`) items, all cache entries, all non-git directories, and any git repo that is unpushed, diverged, missing a remote, or has `> 0` uncommitted files.
   - Non-git single-file sessions (`.jsonl`) are excluded unless the user explicitly opts in (`auto_clean_files = true`).
5. **Audit Log**: Every deletion (manual or automatic, Recycle Bin or permanent) is appended to `%APPDATA%\session-janitor\history.jsonl`.
