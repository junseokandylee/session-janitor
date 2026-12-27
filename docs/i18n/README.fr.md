<div align="center">

# session-janitor

**Une application légère dans la zone de notification Windows 11 qui détecte et nettoie en toute sécurité les anciennes sessions et caches d’outils de développement IA — avec vérification Git hors ligne.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · **Français** · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## Pourquoi session-janitor ?

Les agents et IDE de codage IA (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline, etc.) accumulent silencieusement **des gigaoctets** d’anciens espaces de travail, journaux `.jsonl` et caches Electron. Supprimer ces dossiers à la main comporte le risque de perdre des commits Git non poussés sur GitHub.

**session-janitor** reste discrètement dans la barre système Windows, analyse **plus de 18 outils IA** (y compris `PATH`, Scoop, Chocolatey, Store/MSIX et versions portables) en **moins de 0,5 seconde**, vérifie l’état Git **totalement hors ligne** et vous permet de libérer de l’espace en deux clics.

---

## Captures d’écran

| Mode Clair (Liste de nettoyage) | Mode Sombre (Liste de nettoyage) |
|---|---|
| ![Mode Clair](../screenshots/sessions-light.png) | ![Mode Sombre](../screenshots/sessions-dark.png) |

| Outils pris en charge | Paramètres |
|---|---|
| ![Outils](../screenshots/tools-light.png) | ![Paramètres](../screenshots/settings-light.png) |

---

## Fonctionnalités clés

- **18+ outils IA intégrés + dossiers personnalisés** : CLI, applications bureau, IDE IA et extensions VS Code, ainsi que vos propres dossiers (`*.jsonl`, etc.).
- **Détection en 5 couches** : `PATH` + shims Scoop, variables d’environnement (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Registre Windows (`Uninstall`/`App Paths`), paquets MSIX `LocalCache` et dossiers portables `data\user-data`.
- **Vérification Git hors ligne à 2 niveaux** : Lecture directe des fichiers `.git` (Niveau 1) + `git status`/`rev-list` (Niveau 2) sans connexion réseau ni authentification GitHub.
- **Sélection sûre en un clic** : Sélectionne automatiquement les dépôts poussés, caches sûrs et anciens journaux tout en excluant les dépôts contenant des modifications non poussées.
- **Analyse ultrarapide (~0,3 s)** : Court-circuit immédiat (`measure_if_stale()`) dès qu’un fichier récent est détecté + parallélisme maîtrisé.
- **Sécurité maximale** : Ne touche jamais aux index/bases (`session_index.jsonl`, `db.sqlite`), liste blanche stricte pour les caches desktop (exclut `Local Storage` et `IndexedDB`), épinglage de protection, Corbeille Windows et journal d’audit `history.jsonl`.

---

## Comment ça fonctionne

```mermaid
flowchart LR
    A["1. Index de détection (5 couches)<br/>PATH · Env · Registre · MSIX"] --> B["2. Collecte parallèle<br/>Dossiers · Extensions · Caches"]
    B --> C["3. Court-circuit rapide<br/>Ignore les projets actifs"]
    C --> D["4. Vérification Git hors ligne<br/>Niveau 1(.git) · Niveau 2(git CLI)"]
    D --> E["5. Nettoyage sûr<br/>GUI · Corbeille · Nettoyage auto"]
    E --> F["6. Historique<br/>history.jsonl"]
```

Voir [docs/ARCHITECTURE.md](../ARCHITECTURE.md) et [docs/USAGE.md](../USAGE.md) pour la documentation complète.

---

## Téléchargement et installation

Téléchargez la dernière version depuis **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)** :

- **Installateur Windows (x64 / ARM64, Recommandé)** : `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — double-cliquez pour installer sans droits administrateur.
- **Archive portable ZIP (x64 / ARM64)** : `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — décompressez et lancez `session-janitor.exe`.
- **CLI (PowerShell)** :
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## Compiler depuis les sources

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## Licence

[MIT License](../../LICENSE)
