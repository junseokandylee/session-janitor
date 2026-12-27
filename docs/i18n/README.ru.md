<div align="center">

# session-janitor

**Быстрое и лёгкое приложение в трее Windows 11 для поиска и безопасной очистки устаревших сессий и кэшей ИИ-инструментов разработки — с офлайн-проверкой статуса Git.**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · **Русский** · [हिन्दी](README.hi.md)

</div>

---

## Зачем нужен session-janitor?

ИИ-инструменты разработки (Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline и др.) незаметно накапливают **гигабайты** старых рабочих пространств, журналов `.jsonl` и кэшей Electron. Удалять их вручную долго и опасно: случайное удаление папки с неотправленными коммитами Git может привести к потере работы.

**session-janitor** работает в системном трее Windows, сканирует **18+ ИИ-инструментов** (включая `PATH`, Scoop, Chocolatey, Store/MSIX и портативные версии) менее чем за **0,5 секунды**, проверяет статус отправки в Git **полностью офлайн** и безопасно освобождает место в два клика.

---

## Скриншоты

| Светлая тема (Список очистки) | Тёмная тема (Список очистки) |
|---|---|
| ![Светлая тема](../screenshots/sessions-light.png) | ![Тёмная тема](../screenshots/sessions-dark.png) |

| Поддерживаемые инструменты | Настройки |
|---|---|
| ![Инструменты](../screenshots/tools-light.png) | ![Настройки](../screenshots/settings-light.png) |

---

## Основные возможности

- **18+ встроенных ИИ-инструментов + пользовательские папки**: CLI-агенты, десктопные приложения, ИИ-IDE и расширения VS Code, а также произвольные папки с шаблонами (`*.jsonl` и др.).
- **5-уровневое обнаружение**: Находит нестандартные установки через `PATH` + Scoop `.shim`, переменные окружения (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), реестр Windows (`Uninstall`/`App Paths`), пакеты MSIX `LocalCache` и портативные `data\user-data`.
- **Двухуровневая офлайн-проверка Git**: Читает файлы `.git` напрямую (уровень 1) и уточняет через `git status`/`rev-list` (уровень 2) без интернета и входа в GitHub.
- **Безопасный выбор в один клик**: Выбирает отправленные репозитории, безопасные кэши и старые логи, автоматически исключая все неотправленные или изменённые проекты.
- **Молниеносное сканирование (~0,3 с)**: `measure_if_stale()` немедленно прерывает обход при обнаружении свежего файла и использует ограниченный пул потоков.
- **Гарантии безопасности**: Никогда не удаляет индексы и БД (`session_index.jsonl`, `db.sqlite`), использует строгий белый список кэшей (не трогает `Local Storage` и `IndexedDB`), поддерживает закрепление сессий, Корзину Windows и журнал `history.jsonl`.

---

## Как это работает

```mermaid
flowchart LR
    A["1. 5-уровневый поиск<br/>PATH · Env · Реестр · MSIX"] --> B["2. Параллельный сбор<br/>Папки · Файлы · Кэши"]
    B --> C["3. Быстрое отсечение<br/>Мгновенный пропуск активных папок"]
    C --> D["4. Офлайн-проверка Git<br/>Уровень 1(.git) · Уровень 2(git CLI)"]
    D --> E["5. Безопасная очистка<br/>GUI · Корзина · Автоочистка"]
    E --> F["6. Журнал<br/>history.jsonl"]
```

Подробности смотрите в [docs/ARCHITECTURE.md](../ARCHITECTURE.md) и [docs/USAGE.md](../USAGE.md).

---

## Загрузка и установка

Скачайте последнюю версию на странице **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)**:

- **Установщик Windows (x64 / ARM64, рекомендуется)**: `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — установка в меню «Пуск» двойным кликом без прав администратора.
- **Портативный ZIP (x64 / ARM64)**: `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — распакуйте и запустите `session-janitor.exe`.
- **CLI (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## Сборка из исходного кода

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## Лицензия

[MIT License](../../LICENSE)
