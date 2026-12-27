<div align="center">

# session-janitor

**오래된 AI 코딩 도구 세션과 캐시를 빠르게 찾아 안전하게 정리하는 Windows 11 트레이 앱 (오프라인 Git 푸시 상태 검사 지원)**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · **한국어** · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · [हिन्दी](README.hi.md)

</div>

---

## 소개

Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf, Cline 같은 AI 코딩 도구를 쓰다 보면 오래된 스크래치 워크스페이스, 세션 로그(`.jsonl`), 데스크톱 웹 캐시가 디스크에 **수 GB~수십 GB**씩 쌓입니다. 하지만 GitHub에 아직 푸시하지 않은 작업 폴더를 실수로 지우면 큰 손실이 생깁니다.

**session-janitor**는 Windows 트레이에 가볍게 상주하면서 **18개 이상의 AI 코딩 도구**(`PATH`, Scoop, Chocolatey, Store/MSIX, 포터블 설치 포함)를 **0.5초 이내**에 스캔하고, 모든 작업 폴더의 **Git 푸시 상태를 네트워크 없이 로컬에서 판별**해 안전한 항목만 원클릭으로 정리할 수 있게 해줍니다.

---

## 스크린샷

| 라이트 모드 (정리 목록) | 다크 모드 (정리 목록) |
|---|---|
| ![정리 목록 라이트](../screenshots/sessions-light.png) | ![정리 목록 다크](../screenshots/sessions-dark.png) |

| 지원 도구 (개별 켜기/끄기) | 설정 (Windows 11 스타일) |
|---|---|
| ![지원 도구](../screenshots/tools-light.png) | ![설정](../screenshots/settings-light.png) |

---

## 핵심 기능

- **18개 내장 AI 도구 + 사용자 지정 폴더**: CLI, 데스크톱 앱, AI IDE, VS Code 확장을 자동 감지하며 설정에서 임의 폴더/확장자 패턴(`*.jsonl` 등)도 추가 가능합니다.
- **5단계 비표준 설치 자동 탐지**: 기본 경로 외에 `PATH` + Scoop `.shim`, 환경 변수(`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*` 등), Windows 레지스트리(`Uninstall`/`App Paths`), Store MSIX `Packages\*\LocalCache`, 포터블 IDE `data\user-data`까지 자동 감지합니다.
- **오프라인 2단계 Git 푸시 상태 검사**: GitHub 로그인이나 인터넷 없이 `.git` 파일 파싱(Tier 1) + `git` CLI(Tier 2)로 `✓ 푸시됨` / `↑N 미푸시` / `⇅ 분기` / `커밋 안 됨 N` / `원격 없음`을 표시합니다(최대 2depth, 8개 하위 저장소 최악 상태 집계).
- **원클릭 안전 항목 선택**: **안전 항목 선택** 버튼으로 푸시 완료 저장소·화이트리스트 캐시·오래된 로그만 골라 선택하고 미푸시/변경 저장소는 자동 제외합니다.
- **초고속 병렬 스캔 (~0.3초)**: 활성 워크스페이스는 최근 수정 파일 1개만 만나도 즉시 순회를 중단(`measure_if_stale`)하고, 병렬 워커 풀로 빠르게 측정합니다.
- **Windows 11 Fluent 네이티브 UI & HiDPI V2**: Windows 시스템 라이트/다크 모드 및 강조색 자동 연동, Per-Monitor V2 HiDPI 선명 렌더링.
- **철저한 안전장치**:
  - `session_index.jsonl`, `db.sqlite` 같은 인덱스/DB는 절대 건드리지 않습니다.
  - 데스크톱 앱은 화이트리스트 캐시만 정리하며 대화 데이터(`Local Storage`, `IndexedDB`)는 절대 삭제하지 않습니다.
  - 중요 세션 **보호(고정)**, **휴지통 사용** 옵션, `history.jsonl` 영구 정리 기록, 안전 조건 한정 **예약 자동 정리**(기본 꺼짐) 제공.

---

## 동작 방식

```mermaid
flowchart LR
    A["1. 5단계 탐지 인덱스<br/>PATH · 환경변수 · 레지스트리 · MSIX"] --> B["2. 병렬 수집기<br/>하위항목 · 확장자파일 · 캐시폴더"]
    B --> C["3. 조기 중단 측정<br/>최근 수정 파일 발견 시 즉시 스킵"]
    C --> D["4. 오프라인 Git 검사<br/>Tier 1(.git 파싱) + Tier 2(git CLI)"]
    D --> E["5. 안전 삭제<br/>GUI 확인 · 휴지통 · 자동 정리"]
    E --> F["6. 정리 기록<br/>history.jsonl"]
```

1. **탐지**: 스캔 시작 시 `PATH`, Scoop shim, 환경변수, 레지스트리, MSIX 패키지를 한 번에 인덱싱합니다.
2. **측정**: 기준 기간(기본 **30일**) 동안 수정되지 않은 항목만 수집합니다. 활성 폴더는 첫 번째 최근 파일을 만나는 즉시 건너뜁니다.
3. **Git 판정**: 로컬 `.git` ref와 `git status`/`rev-list`로 미푸시 커밋과 커밋 안 된 변경을 오프라인 판정합니다.
4. **정리 및 기록**: 삭제 전 확인 창(주의 항목 1클릭 제외 지원)을 거쳐 정리하고 `%APPDATA%\session-janitor\history.jsonl`에 기록합니다.

자세한 내부 구조는 [아키텍처 문서](../ARCHITECTURE.md)와 [사용법 가이드](../USAGE.md)를 참고하세요.

---

## 지원 도구

| 구분 | 지원 도구 |
|---|---|
| **CLI** | Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Antigravity CLI, DeepSeek |
| **데스크톱** | Claude Desktop, ChatGPT Desktop, Gemini Desktop, Kimi Desktop |
| **IDE** | VS Code (Insiders / VSCodium / 포터블 포함), Cursor, Windsurf, Trae |
| **확장** | Cline, Roo Code, Kilo Code (감지된 모든 IDE 루트에서 통합 탐색) |
| **사용자 지정** | 설정 탭에서 폴더 및 패턴(`*.jsonl` 등) 직접 추가 |

---

## 다운로드 및 설치

**[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)** 에서 원하는 배포본을 받으세요:

| 배포 형태 | 아키텍처 | 파일명 | 설명 |
|---|---|---|---|
| **설치 파일 (권장)** | x64 (Intel/AMD) | `session-janitor-v1.2.0-windows-x64-setup.exe` | 더블클릭으로 시작 메뉴 및 앱 목록에 간편 설치 (관리자 권한 불필요) |
| **포터블 (무설치)** | x64 (Intel/AMD) | `session-janitor-v1.2.0-windows-x64-portable.zip` | 압축 해제 후 `session-janitor.exe` 바로 실행 |
| **설치 파일 (ARM64)** | ARM64 (Snapdragon) | `session-janitor-v1.2.0-windows-arm64-setup.exe` | Windows 11 ARM64 네이티브 간편 설치 파일 (관리자 권한 불필요) |
| **포터블 (ARM64)** | ARM64 (Snapdragon) | `session-janitor-v1.2.0-windows-arm64-portable.zip` | Windows 11 ARM64 네이티브 포터블 ZIP |
| **체크섬** | 전체 | `SHA256SUMS.txt` | SHA-256 무결성 검증용 |

### 기본 사용법
- **트레이 좌클릭**: 정리 목록 창 열기 / **우클릭**: 설정 · 지금 스캔 · 종료
- **창 닫기(`×`)**: 트레이로 숨겨지며 매일 **새벽 4시**(설정 변경 가능) 자동 스캔 유지
- **CLI 모드 (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
.\session-janitor.exe --install --yes
```

---

## 소스에서 빌드

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

---

## 라이선스

[MIT License](../../LICENSE)
