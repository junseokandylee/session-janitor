<div align="center">

# session-janitor

**Um aplicativo leve para a bandeja do Windows 11 que encontra e limpa com segurança sessões antigas e caches de ferramentas de programação com IA — com verificação offline de status do Git.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Português** · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## Por que usar o session-janitor?

Agentes e IDEs de programação com IA (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline, etc.) acumulam silenciosamente **gigabytes** de workspaces antigos, logs `.jsonl` e caches Electron. Apagar tudo manualmente é arriscado quando há commits do Git ainda não enviados para o GitHub.

O **session-janitor** roda na bandeja do Windows, escaneia **18+ ferramentas de IA** (incluindo `PATH`, Scoop, Chocolatey, Store/MSIX e versões portáteis) em **menos de 0,5 segundo**, verifica o status do Git **totalmente offline** e libera espaço com segurança em dois cliques.

---

## Capturas de tela

| Modo Claro (Lista de limpeza) | Modo Escuro (Lista de limpeza) |
|---|---|
| ![Modo Claro](../screenshots/sessions-light.png) | ![Modo Escuro](../screenshots/sessions-dark.png) |

| Ferramentas compatíveis | Configurações |
|---|---|
| ![Ferramentas](../screenshots/tools-light.png) | ![Configurações](../screenshots/settings-light.png) |

---

## Principais recursos

- **18+ ferramentas de IA + pastas personalizadas**: CLI, apps desktop, IDEs de IA e extensões do VS Code, além de pastas personalizadas (`*.jsonl`, etc.).
- **Detecção em 5 camadas**: Encontra instalações fora do padrão via `PATH` + shims do Scoop, variáveis de ambiente (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Registro do Windows (`Uninstall`/`App Paths`), pacotes MSIX `LocalCache` e diretórios portáteis `data\user-data`.
- **Verificação Git offline em 2 níveis**: Lê referências `.git` localmente (Nível 1) e refina com `git status`/`rev-list` (Nível 2) sem rede ou login no GitHub.
- **Seleção segura em um clique**: Seleciona apenas repositórios já enviados, caches seguros e logs antigos, ignorando automaticamente trabalhos não enviados ou modificados.
- **Varredura ultrarrápida (~0,3 s)**: `measure_if_stale()` interrompe a busca no primeiro arquivo recente e utiliza pool paralelo limitado.
- **Segurança garantida**: Nunca remove índices/bancos (`session_index.jsonl`, `db.sqlite`), usa lista branca estrita para caches desktop (não toca em `Local Storage` nem `IndexedDB`), permite fixar sessões, usar a Lixeira do Windows e registra tudo em `history.jsonl`.

---

## Como funciona

```mermaid
flowchart LR
    A["1. Índice de descoberta (5 camadas)<br/>PATH · Env · Registro · MSIX"] --> B["2. Coleta paralela<br/>Pastas · Extensões · Caches"]
    B --> C["3. Curto-circuito rápido<br/>Pula projetos ativos na hora"]
    C --> D["4. Verificação Git offline<br/>Nível 1(.git) · Nível 2(git CLI)"]
    D --> E["5. Limpeza segura<br/>GUI · Lixeira · Autolimpeza"]
    E --> F["6. Histórico<br/>history.jsonl"]
```

Consulte [docs/ARCHITECTURE.md](../ARCHITECTURE.md) e [docs/USAGE.md](../USAGE.md) para detalhes completos.

---

## Download e instalação

Baixe a versão mais recente em **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)**:

- **Instalador Windows (x64 / ARM64, Recomendado)**: `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — clique duplo para instalar sem precisar de administrador.
- **ZIP Portátil (x64 / ARM64)**: `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — extraia e execute `session-janitor.exe`.
- **CLI (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## Compilar a partir do código-fonte

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## Licença

[MIT License](../../LICENSE)
