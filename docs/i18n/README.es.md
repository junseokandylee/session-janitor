<div align="center">

# session-janitor

**Una aplicación ligera para la bandeja del sistema de Windows 11 que detecta y limpia de forma segura sesiones y cachés obsoletas de herramientas de programación con IA — con verificación offline del estado de Git.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · **Español** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## ¿Por qué session-janitor?

Las herramientas de programación con IA (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline, etc.) acumulan silenciosamente **gigabytes** de espacios de trabajo antiguos, registros `.jsonl` y cachés de Electron. Limpiarlos manualmente es lento y arriesgado si quedan commits de Git sin subir a GitHub.

**session-janitor** se ejecuta en la bandeja de Windows, escanea **más de 18 herramientas de IA** (incluyendo instalaciones en `PATH`, Scoop, Chocolatey, Store/MSIX y portátiles) en **menos de 0,5 segundos**, verifica el estado de Git **completamente sin conexión** y te permite liberar espacio con seguridad en dos clics.

---

## Capturas de pantalla

| Modo Claro (Lista de limpieza) | Modo Oscuro (Lista de limpieza) |
|---|---|
| ![Modo Claro](../screenshots/sessions-light.png) | ![Modo Oscuro](../screenshots/sessions-dark.png) |

| Herramientas compatibles | Configuración |
|---|---|
| ![Herramientas](../screenshots/tools-light.png) | ![Configuración](../screenshots/settings-light.png) |

---

## Características principales

- **18+ herramientas de IA + carpetas personalizadas**: Soporta agentes CLI, apps de escritorio, IDEs y extensiones de VS Code, además de carpetas definidas por el usuario (`*.jsonl`, etc.).
- **Detección en 5 capas**: Encuentra instalaciones no estándar mediante `PATH` + shims de Scoop, variables de entorno (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Registro de Windows (`Uninstall`/`App Paths`), paquetes MSIX `LocalCache` y modos portátiles `data\user-data`.
- **Verificación Git offline en 2 niveles**: Analiza `.git` localmente (Nivel 1) y refina con `git status`/`rev-list` (Nivel 2) sin iniciar sesión en GitHub ni usar red.
- **Selección segura en un clic**: Selecciona repositorios ya subidos, cachés seguras y registros antiguos, excluyendo automáticamente los trabajos sin subir o sin commitear.
- **Escaneo ultrarrápido (~0,3 s)**: `measure_if_stale()` interrumpe el recorrido en cuanto encuentra un archivo reciente y utiliza hilos paralelos acotados.
- **Garantías de seguridad**: Nunca elimina índices ni bases de datos (`session_index.jsonl`, `db.sqlite`), usa lista blanca estricta para cachés de escritorio (nunca toca `Local Storage` ni `IndexedDB`), permite fijar sesiones, mover a la Papelera de reciclaje y registra todo en `history.jsonl`.

---

## Cómo funciona

```mermaid
flowchart LR
    A["1. Índice de detección (5 capas)<br/>PATH · Env · Registro · MSIX"] --> B["2. Recolección paralela<br/>Carpetas · Extensiones · Cachés"]
    B --> C["3. Cortocircuito rápido<br/>Omite proyectos activos al instante"]
    C --> D["4. Verificación Git offline<br/>Nivel 1(.git) · Nivel 2(git CLI)"]
    D --> E["5. Limpieza segura<br/>GUI · Papelera · Autolimpieza"]
    E --> F["6. Auditoría<br/>history.jsonl"]
```

Consulta [docs/ARCHITECTURE.md](../ARCHITECTURE.md) y [docs/USAGE.md](../USAGE.md) para más detalles.

---

## Descarga e instalación

Descarga la última versión desde **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)**:

- **Instalador Windows (x64 / ARM64, Recomendado)**: `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — doble clic para instalar en el Menú Inicio sin permisos de administrador.
- **Portátil ZIP (x64 / ARM64)**: `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — descomprime y ejecuta `session-janitor.exe` directamente.
- **CLI (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## Compilar desde el código fuente

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## Licencia

[MIT License](../../LICENSE)
