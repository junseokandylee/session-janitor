<div align="center">

# session-janitor

**一款轻量快速的 Windows 11 系统托盘应用，用于自动发现并安全清理过期的 AI 编程工具会话与缓存 — 内置离线 Git 推送状态检查。**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · **简体中文** · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## 为什么选择 session-janitor？

Claude Code、Codex CLI、ZCode、OpenCode、Gemini CLI、Cursor、Windsurf、Cline 等 AI 编程工具会在本地悄悄累积**数 GB 甚至数十 GB** 的旧工作区、对话日志（`.jsonl`）与 Electron 缓存。手动清理既耗时又危险——误删尚未推送到 GitHub 的工作区可能丢失数小时的工作成果。

**session-janitor** 常驻 Windows 系统托盘，可在 **0.5 秒内** 扫描 **18+ 款 AI 编程工具**（支持 `PATH`、Scoop、Chocolatey、Store/MSIX 与便携版安装），**无需联网即可离线检查每个工作区的 Git 推送状态**，让你两步安全释放磁盘空间。

---

## 界面截图

| 浅色模式（清理列表） | 深色模式（清理列表） |
|---|---|
| ![浅色模式](../screenshots/sessions-light.png) | ![深色模式](../screenshots/sessions-dark.png) |

| 支持的工具（单独开关） | 设置与定时扫描 |
|---|---|
| ![支持的工具](../screenshots/tools-light.png) | ![设置](../screenshots/settings-light.png) |

---

## 核心特性

- **内置 18+ AI 工具 + 自定义目录**：覆盖 CLI 代理、桌面应用、AI IDE 与 VS Code 扩展，并支持自定义文件夹及通配符（如 `*.jsonl`）。
- **5 层非标准路径发现引擎**：自动通过 `PATH` + Scoop `.shim`、环境变量（`CLAUDE_CONFIG_DIR`、`CODEX_HOME`、`VSCODE_PORTABLE`、`XDG_*`）、Windows 注册表（`Uninstall` / `App Paths`）、MSIX 商店 `Packages\*\LocalCache` 以及便携版 `data\user-data` 发现工具。
- **两级离线 Git 推送检查**：无需登录 GitHub 或网络连接，直接解析 `.git` 引用（Tier 1）并结合 `git status`/`rev-list`（Tier 2）显示 `已推送`、`未推送 ↑N`、`已分叉`、`未提交 N`、`无远程仓库` 徽章（最多聚合 2 层深度、8 个子仓库的最严格状态）。
- **一键安全选择**：点击 **安全项选择** 自动勾选已推送且无修改的仓库、安全缓存与过期日志，自动排除所有未推送或有本地改动的项目。
- **极速并行扫描（~0.3 秒）**：`measure_if_stale()` 一旦发现近期修改文件即刻中断遍历，毫秒级跳过庞大的活跃项目（`node_modules`、`target`）。
- **多重安全保护**：
  - 绝不删除工具索引或数据库（如 `session_index.jsonl`、`db.sqlite`）。
  - 桌面应用缓存采用严格**白名单**机制，绝不触碰聊天记录（`Local Storage`、`IndexedDB`）。
  - 支持固定保护重要会话、Windows 回收站模式、`history.jsonl` 永久审计日志，以及默认关闭的严格条件自动清理。

---

## 工作原理

```mermaid
flowchart LR
    A["1. 5层发现索引<br/>PATH · 环境变量 · 注册表 · MSIX"] --> B["2. 并行采集<br/>子目录 · 扩展名文件 · 缓存目录"]
    B --> C["3. 提前短路测量<br/>发现新文件立即跳过活跃目录"]
    C --> D["4. 离线 Git 检查<br/>Tier 1(.git解析) · Tier 2(git CLI)"]
    D --> E["5. 安全清理<br/>GUI 确认 · 回收站 · 定时自动清理"]
    E --> F["6. 审计记录<br/>history.jsonl"]
```

1. **工具发现**：单次构建内存索引（不启动外部查找进程），定位默认与非标准安装路径。
2. **过期判定**：按设定的未修改天数（默认 **30 天**）并行扫描，活跃目录遇到首个新文件即跳过。
3. **离线 Git 校验**：解析本地 `.git` 引用并运行带超时和 `CREATE_NO_WINDOW` 的 `git` 检查未推送提交与脏文件。
4. **执行与审计**：确认弹窗中支持一键剔除风险项，每次清理自动记录到 `%APPDATA%\session-janitor\history.jsonl`。

详细说明请参阅 [架构文档](../ARCHITECTURE.md) 与 [完整使用指南](../USAGE.md)。

---

## 支持的工具

| 类别 | 工具 |
|---|---|
| **CLI** | Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Antigravity CLI, DeepSeek |
| **桌面应用** | Claude Desktop, ChatGPT Desktop, Gemini Desktop, Kimi Desktop |
| **IDE** | VS Code（含 Insiders、VSCodium 与便携版）, Cursor, Windsurf, Trae |
| **扩展** | Cline, Roo Code, Kilo Code（自动跨所有已检测 IDE 搜索） |
| **自定义** | 在设置中自由添加目录和扩展名模式（如 `*.jsonl`） |

---

## 下载与安装

前往 **[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)** 下载：

| 发行版本 | 架构 | 文件名 | 适用场景 |
|---|---|---|---|
| **一键安装版（推荐）** | x64 / ARM64 | `session-janitor-v1.2.0-windows-{x64\|arm64}-setup.exe` | 双击即可安装到开始菜单与“应用和功能”（无需管理员权限） |
| **绿色便携版** | x64 / ARM64 | `session-janitor-v1.2.0-windows-{x64\|arm64}-portable.zip` | 解压即用，无需安装 |
| **校验文件** | 全部 | `SHA256SUMS.txt` | SHA-256 校验 |

### CLI 用法（PowerShell）
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
.\session-janitor.exe --install --yes
```

---

## 从源码构建

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## 许可证

[MIT License](../../LICENSE)
