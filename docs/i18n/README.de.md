<div align="center">

# session-janitor

**Eine schnelle, leichtgewichtige Windows-11-Tray-App zum sicheren Auffinden und Bereinigen veralteter Sitzungen und Caches von KI-Programmierwerkzeugen — mit Offline-Git-Push-Prüfung.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · **Deutsch** · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## Warum session-janitor?

Moderne KI-Coding-Tools (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline usw.) sammeln unbemerkt **Gigabytes** an alten Workspaces, `.jsonl`-Sitzungsprotokollen und Electron-Caches an. Manuelles Löschen ist mühsam und riskant, wenn noch ungesicherte Git-Commits lokal liegen.

**session-janitor** läuft ressourcenschonend im Windows-Infobereich, scannt **18+ KI-Tools** (inkl. `PATH`, Scoop, Chocolatey, Store/MSIX und portabler Installationen) in **unter 0,5 Sekunden**, prüft den Git-Push-Status **komplett offline** und gibt Speicherplatz sicher mit zwei Klicks frei.

---

## Screenshots

| Heller Modus (Bereinigungsliste) | Dunkler Modus (Bereinigungsliste) |
|---|---|
| ![Heller Modus](../screenshots/sessions-light.png) | ![Dunkler Modus](../screenshots/sessions-dark.png) |

| Unterstützte Tools | Einstellungen |
|---|---|
| ![Tools](../screenshots/tools-light.png) | ![Einstellungen](../screenshots/settings-light.png) |

---

## Hauptfunktionen

- **18+ KI-Tools + benutzerdefinierte Ordner**: CLI-Agenten, Desktop-Apps, KI-IDEs und VS-Code-Erweiterungen sowie eigene Ordner/Muster (`*.jsonl` usw.).
- **5-Schichten-Erkennung**: Erkennt nicht-standardmäßige Pfade über `PATH` + Scoop-Shims, Umgebungsvariablen (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Windows-Registry (`Uninstall`/`App Paths`), MSIX-`LocalCache` und portable `data\user-data`-Ordner.
- **Offline-2-Stufen-Git-Prüfung**: Liest `.git`-Refs direkt (Stufe 1) und verfeinert per `git status`/`rev-list` (Stufe 2) ganz ohne Netzwerk oder GitHub-Login.
- **Sichere Ein-Klick-Auswahl**: Wählt nur gepushte Repos, sichere Caches und veraltete Logs aus — nicht gepushte oder geänderte Workspaces werden automatisch ausgeschlossen.
- **Blitzschneller Scan (~0,3 s)**: `measure_if_stale()` bricht beim ersten aktuellen Datei-Zeitstempel sofort ab und überspringt große aktive Projekte (`node_modules`, `target`).
- **Sicherheitsgarantien**: Löscht niemals Indizes/Datenbanken (`session_index.jsonl`, `db.sqlite`), strikte Whitelist für Desktop-Caches (kein Zugriff auf `Local Storage`/`IndexedDB`), Anpinnen zum Schutz, Papierkorb-Modus und `history.jsonl`-Protokoll.

---

## Funktionsweise

```mermaid
flowchart LR
    A["1. 5-Schichten-Erkennung<br/>PATH · Env · Registry · MSIX"] --> B["2. Parallele Erfassung<br/>Ordner · Dateien · Caches"]
    B --> C["3. Frühzeitiger Abbruch<br/>Aktive Projekte sofort überspringen"]
    C --> D["4. Offline-Git-Prüfung<br/>Stufe 1(.git) · Stufe 2(git CLI)"]
    D --> E["5. Sicheres Löschen<br/>GUI · Papierkorb · Auto-Clean"]
    E --> F["6. Protokoll<br/>history.jsonl"]
```

Weitere Details finden Sie in [docs/ARCHITECTURE.md](../ARCHITECTURE.md) und [docs/USAGE.md](../USAGE.md).

---

## Download & Installation

Aktuelle Version unter **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)**:

- **Windows-Installer (x64 / ARM64, Empfohlen)**: `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — Doppelklick zur Installation ohne Adminrechte.
- **Portable ZIP (x64 / ARM64)**: `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — entpacken und `session-janitor.exe` direkt starten.
- **CLI (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## Aus dem Quellcode kompilieren

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## Lizenz

[MIT License](../../LICENSE)
