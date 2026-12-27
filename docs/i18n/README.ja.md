<div align="center">

# session-janitor

**古い AI コーディングツールのセッションとキャッシュを高速に検出し、安全に整理する Windows 11 トレイアプリ（オフライン Git プッシュ状態確認付き）**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · **日本語** · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## session-janitor とは？

Claude Code、Codex CLI、ZCode、OpenCode、Gemini CLI、Cursor、Windsurf、Cline などの AI コーディングツールを使い続けると、古いワークスペースやセッションログ（`.jsonl`）、Electron キャッシュが気づかないうちに**数 GB〜数十 GB** も蓄積します。しかし、GitHub に未プッシュの変更が残ったフォルダを誤って削除すると大きな損失につながります。

**session-janitor** は Windows のタスクトレイに軽量常駐し、**18 種類以上の AI コーディングツール**（`PATH`、Scoop、Chocolatey、Store/MSIX、ポータブル版を含む）を **0.5 秒未満**でスキャン。すべてのワークスペースの **Git プッシュ状態を完全オフラインで判定**し、安全な項目だけをワンクリックで整理できます。

---

## スクリーンショット

| ライトモード（クリーンアップ一覧） | ダークモード（クリーンアップ一覧） |
|---|---|
| ![ライトモード](../screenshots/sessions-light.png) | ![ダークモード](../screenshots/sessions-dark.png) |

| 対応ツール（個別 ON/OFF） | 設定とスケジュール |
|---|---|
| ![対応ツール](../screenshots/tools-light.png) | ![設定](../screenshots/settings-light.png) |

---

## 主な機能

- **18+ 種の AI ツール標準対応 + カスタムフォルダ**: CLI エージェント、デスクトップアプリ、AI IDE、VS Code 拡張機能に加え、任意のフォルダ・パターン（`*.jsonl` など）を追加可能。
- **5 層の非標準インストール検出**: `PATH` + Scoop `.shim`、環境変数（`CLAUDE_CONFIG_DIR`、`CODEX_HOME`、`VSCODE_PORTABLE`、`XDG_*`）、Windows レジストリ（`Uninstall`/`App Paths`）、MSIX ストアの `Packages\*\LocalCache`、ポータブル IDE の `data\user-data` まで自動検出。
- **オフライン 2 段階 Git プッシュ状態確認**: GitHub ログインや通信なしで `.git` を直接解析（Tier 1）し、`git status`/`rev-list`（Tier 2）でプッシュ済み・未プッシュ・分岐・未コミット・リモートなしを判定。
- **ワンクリック安全選択**: プッシュ済みで変更のないリポジトリ・ホワイトリストキャッシュ・古いログだけを自動選択し、未プッシュ作業は確実に除外します。
- **超高速並列スキャン（約 0.3 秒）**: `measure_if_stale()` が新しいファイルを 1 つ検出した時点で走査を打ち切り、巨大なアクティブプロジェクト（`node_modules`/`target`）を瞬時にスキップします。
- **徹底した安全設計**:
  - インデックスや DB（`session_index.jsonl`、`db.sqlite`）は絶対に削除しません。
  - デスクトップキャッシュは厳格な**ホワイトリスト方式**で、会話データ（`Local Storage`、`IndexedDB`）には一切触れません。
  - 重要セッションのピン留め保護、ごみ箱移動モード、`history.jsonl` 履歴ログ、安全条件限定の自動クリーンアップ（既定オフ）を搭載。

---

## 動作の仕組み

```mermaid
flowchart LR
    A["1. 5層検出インデックス<br/>PATH · 環境変数 · レジストリ · MSIX"] --> B["2. 並列収集<br/>サブ項目 · 拡張子 · キャッシュ"]
    B --> C["3. 早期打ち切り計測<br/>更新ありフォルダを即スキップ"]
    C --> D["4. オフライン Git 確認<br/>Tier 1(.git解析) · Tier 2(git CLI)"]
    D --> E["5. 安全な削除<br/>GUI確認 · ごみ箱 · 自動整理"]
    E --> F["6. 監査ログ<br/>history.jsonl"]
```

詳細は [アーキテクチャ解説](../ARCHITECTURE.md) と [使い方ガイド](../USAGE.md) をご覧ください。

---

## ダウンロードとインストール

**[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)** から入手できます：

| パッケージ | アーキテクチャ | ファイル名 | 用途 |
|---|---|---|---|
| **インストーラー（推奨）** | x64 / ARM64 | `session-janitor-v1.2.0-windows-{x64\|arm64}-setup.exe` | ダブルクリックでスタートメニュー＆アプリ一覧に登録（管理者権限不要） |
| **ポータブル ZIP** | x64 / ARM64 | `session-janitor-v1.2.0-windows-{x64\|arm64}-portable.zip` | 展開して `session-janitor.exe` をそのまま実行 |
| **チェックサム** | 共通 | `SHA256SUMS.txt` | SHA-256 検証用 |

### CLI モード（PowerShell）
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
.\session-janitor.exe --install --yes
```

---

## ソースからのビルド

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## ライセンス

[MIT License](../../LICENSE)
