//! AI 코딩 도구/하네스 세션 저장소 탐지 및 청소 대상 수집.
//!
//! 기본 경로뿐 아니라 비표준/포터블/패키지 매니저 설치까지 놓치지 않도록
//! 5단계 `DiscoveryIndex`를 스캔당 1회 구축한다 (외부 프로세스 실행 없음):
//!   1. `PATH` 전체 디렉토리 + Scoop `.shim` 해석
//!   2. 도구별 환경 변수 (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*` 등)
//!   3. Windows 레지스트리 (`Uninstall` + `App Paths`, HKCU/HKLM/WOW6432Node)
//!   4. MSIX / Store 가상화 AppData (`%LOCALAPPDATA%\Packages\*\LocalCache`)
//!   5. 변형(Insiders/VSCodium/포터블) + 다중 IDE 확장 탐색 + 경로 중복 제거
//!
//! 각 도구는 `ToolDef`로 정의되고, `build(&DiscoveryIndex)`가 `ToolDiscovery`(실제
//! 청소 대상 `Source` + 감지 힌트 경로)를 반환한다. Source는 세 가지 수집 모드를 가진다:
//! - Children : 루트 바로 아래 항목 각각이 세션 단위 (filter 접두어 선택)
//! - FilesExt : 루트 아래 재귀로 확장자 일치 파일 각각이 세션 단위 (sidecar 폴더 병합)
//! - WholeDir : 루트 폴더 자체가 하나의 캐시 항목 (내용물만 삭제, 폴더 유지)

use crate::model::{is_stale, measure, measure_if_stale, Category, SessionEntry, ToolInfo};
use crate::settings::{CustomSource, Settings};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

#[derive(Debug, Clone)]
pub enum CollectMode {
    Children {
        prefix: Option<&'static str>,
    },
    FilesExt {
        ext: Cow<'static, str>,
        /// 파일 이름(확장자 제외)과 같은 이름의 폴더를 함께 측정/삭제 (claude projects)
        sidecar_dir: bool,
    },
    WholeDir,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub root: PathBuf,
    pub mode: CollectMode,
    pub category: Category,
    /// 항목 라벨 (예: "대화 세션", "캐시")
    pub label: &'static str,
}

#[derive(Debug, Default)]
pub struct ToolDiscovery {
    pub sources: Vec<Source>,
    /// PATH/레지스트리/MSIX/환경변수에서 발견한 설치·실행 힌트 (삭제 대상 아님, 표시/감지용)
    pub hints: Vec<String>,
}

pub struct ToolDef {
    pub id: &'static str,
    pub name: &'static str,
    /// "CLI" | "Desktop" | "IDE" | "Ext"
    pub kind: &'static str,
    pub build: fn(&DiscoveryIndex) -> ToolDiscovery,
}

// ---------------------------------------------------------------------------
// 5단계 통합 탐지 인덱스 (스캔당 1회, 서브프로세스 없음)
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct DiscoveryIndex {
    /// 소문자 실행 파일 stem → 발견된 전체 경로 목록 (PATH + Scoop shims 등)
    path_bins: HashMap<String, Vec<PathBuf>>,
    /// 레지스트리 Uninstall/App Paths에서 발견된 (소문자 이름, 설치 폴더 또는 exe 경로)
    reg_installs: Vec<(String, PathBuf)>,
    /// %LOCALAPPDATA%\Packages 의 (소문자 패키지명, 패키지 루트 경로)
    msix_packages: Vec<(String, PathBuf)>,
    /// 모든 감지된 VS Code 계열 IDE의 user-data 루트 (확장 탐지 공유용)
    ide_user_data_roots: Vec<PathBuf>,
}

impl DiscoveryIndex {
    pub fn build() -> Self {
        let mut idx = Self::default();
        if sandbox_home().is_none() {
            idx.scan_path_env();
            idx.scan_registry();
        }
        idx.scan_msix_packages();
        idx.collect_all_ide_roots();
        idx
    }

    fn scan_path_env(&mut self) {
        let mut dirs_to_scan: Vec<PathBuf> = Vec::new();
        let mut seen_dirs: HashSet<String> = HashSet::new();

        let mut push_dir = |p: PathBuf| {
            let key = norm_key(&p);
            if seen_dirs.insert(key) && p.is_dir() {
                dirs_to_scan.push(p);
            }
        };

        if let Some(path_os) = std::env::var_os("PATH") {
            for p in std::env::split_paths(&path_os) {
                if !p.as_os_str().is_empty() {
                    push_dir(p);
                }
            }
        }
        // PATH에 아직 반영되지 않았을 수 있는 대표 사용자 bin 경로 보강
        if let Some(h) = home() {
            push_dir(h.join(".local/bin"));
            push_dir(h.join(".bun/bin"));
            push_dir(h.join(".cargo/bin"));
            push_dir(h.join("scoop/shims"));
        }
        if let Some(r) = roaming() {
            push_dir(r.join("npm"));
        }
        if let Some(l) = local() {
            push_dir(l.join("pnpm"));
        }
        push_dir(PathBuf::from(r"C:\ProgramData\chocolatey\bin"));

        for dir in dirs_to_scan {
            index_bin_dir(&dir, &mut self.path_bins);
        }
    }

    fn scan_registry(&mut self) {
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut push_reg = |name: String, path: PathBuf| {
            let nl = name.to_lowercase();
            let pk = norm_key(&path);
            if !nl.is_empty() && seen.insert((nl.clone(), pk)) {
                self.reg_installs.push((nl, path));
            }
        };

        let uninstall_roots = [
            (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
            (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        ];
        for (hive, subkey) in uninstall_roots {
            let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(subkey, KEY_READ) else {
                continue;
            };
            for sub_name in root.enum_keys().flatten() {
                let Ok(sk) = root.open_subkey_with_flags(&sub_name, KEY_READ) else {
                    continue;
                };
                let Ok(display_name) = sk.get_value::<String, _>("DisplayName") else {
                    continue;
                };
                if let Ok(loc) = sk.get_value::<String, _>("InstallLocation") {
                    let loc = clean_reg_path(&loc);
                    if !loc.is_empty() {
                        let p = PathBuf::from(&loc);
                        if p.exists() {
                            push_reg(display_name.clone(), p);
                            continue;
                        }
                    }
                }
                if let Ok(icon) = sk.get_value::<String, _>("DisplayIcon") {
                    let exe = strip_icon_index(&icon);
                    if !exe.is_empty() {
                        let p = PathBuf::from(&exe);
                        if let Some(parent) = p.parent().filter(|d| d.is_dir()) {
                            push_reg(display_name, parent.to_path_buf());
                        }
                    }
                }
            }
        }

        let app_paths = [
            (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\App Paths"),
            (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\App Paths"),
        ];
        for (hive, subkey) in app_paths {
            let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(subkey, KEY_READ) else {
                continue;
            };
            for exe_key in root.enum_keys().flatten() {
                let Ok(sk) = root.open_subkey_with_flags(&exe_key, KEY_READ) else {
                    continue;
                };
                if let Ok(val) = sk.get_value::<String, _>("") {
                    let cleaned = clean_reg_path(&val);
                    let p = PathBuf::from(&cleaned);
                    if p.exists() {
                        let stem = exe_key
                            .to_lowercase()
                            .trim_end_matches(".exe")
                            .to_string();
                        push_reg(stem, p);
                    }
                }
            }
        }
    }

    fn scan_msix_packages(&mut self) {
        let Some(pkg_root) = local().map(|l| l.join("Packages")) else {
            return;
        };
        let Ok(rd) = std::fs::read_dir(pkg_root) else {
            return;
        };
        for child in rd.flatten() {
            if !child.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = child.file_name().to_string_lossy().to_lowercase();
            self.msix_packages.push((name, child.path()));
        }
    }

    fn collect_all_ide_roots(&mut self) {
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |p: PathBuf| {
            if p.is_dir() && seen.insert(norm_key(&p)) {
                roots.push(p);
            }
        };
        for spec in [
            IdeSpec::vscode(),
            IdeSpec::cursor(),
            IdeSpec::windsurf(),
            IdeSpec::trae(),
        ] {
            for r in self.find_ide_user_data_roots(&spec) {
                add(r);
            }
        }
        self.ide_user_data_roots = roots;
    }

    /// 지정된 실행 파일 이름들(stem, 소문자)에 대해 PATH/Shim에서 발견된 경로 반환.
    fn find_bins(&self, names: &[&str]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for n in names {
            if let Some(paths) = self.path_bins.get(*n) {
                for p in paths {
                    if seen.insert(norm_key(p)) {
                        out.push(p.clone());
                    }
                }
            }
        }
        out
    }

    /// 레지스트리(Uninstall/App Paths)에서 정확 이름 또는 안전한 부분 일치로 설치 경로 반환.
    fn find_reg_dirs(&self, exact_names: &[&str], contains_needles: &[&str]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (name, path) in &self.reg_installs {
            let matched = exact_names.iter().any(|&e| name == e)
                || contains_needles.iter().any(|k| name.contains(k));
            if matched {
                let dir = if path.is_file() {
                    path.parent().map(Path::to_path_buf).unwrap_or_else(|| path.clone())
                } else {
                    path.clone()
                };
                if dir.is_dir() && seen.insert(norm_key(&dir)) {
                    out.push(dir);
                }
            }
        }
        out
    }

    /// MSIX 패키지 중 접두어/키워드가 일치하는 패키지 루트 반환.
    fn find_msix_dirs(&self, prefixes: &[&str]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for (name, path) in &self.msix_packages {
            if prefixes.iter().any(|pfx| name.starts_with(pfx)) {
                out.push(path.clone());
            }
        }
        out
    }

    /// 특정 IDE(VS Code/Cursor/Windsurf/Trae)의 모든 user-data 루트 탐색:
    /// 기본 AppData + 변형(Insiders/VSCodium) + 환경변수 + Scoop persist + PATH/레지스트리 포터블 경로.
    fn find_ide_user_data_roots(&self, spec: &IdeSpec) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |p: PathBuf| {
            if p.is_dir() && seen.insert(norm_key(&p)) {
                roots.push(p);
            }
        };

        // 1) 기본 Roaming AppData 이름들
        if let Some(r) = roaming() {
            for app_name in spec.roaming_names {
                add(r.join(app_name));
            }
        }
        // 2) 환경 변수 (VSCODE_PORTABLE, *_APPDATA 등)
        for var in spec.portable_env_vars {
            if let Some(p) = env_dir(var) {
                add(p.join("user-data"));
                add(p);
            }
        }
        for var in spec.appdata_env_vars {
            if let Some(p) = env_dir(var) {
                for app_name in spec.roaming_names {
                    add(p.join(app_name));
                }
                add(p);
            }
        }
        // 3) Scoop persist
        if let Some(h) = home() {
            for scoop_name in spec.scoop_names {
                add(h.join("scoop/persist").join(scoop_name).join("data/user-data"));
                add(h.join("scoop/apps").join(scoop_name).join("current/data/user-data"));
            }
        }
        // 4) PATH 실행 파일 + 레지스트리 설치 폴더 기준 포터블 `data/user-data`
        let mut install_candidates = self.find_reg_dirs(spec.reg_exact, spec.reg_needles);
        for bin in self.find_bins(spec.bin_names) {
            if let Some(parent) = bin.parent() {
                install_candidates.push(parent.to_path_buf());
                // <install>\bin\code.cmd 형태면 한 단계 상위 폴더가 실제 설치 루트
                if let Some(grand) = parent.parent() {
                    install_candidates.push(grand.to_path_buf());
                }
            }
        }
        for base in install_candidates {
            add(base.join("data/user-data"));
            add(base.join("user-data"));
        }

        roots
    }
}

struct IdeSpec {
    roaming_names: &'static [&'static str],
    portable_env_vars: &'static [&'static str],
    appdata_env_vars: &'static [&'static str],
    scoop_names: &'static [&'static str],
    bin_names: &'static [&'static str],
    reg_exact: &'static [&'static str],
    reg_needles: &'static [&'static str],
}

impl IdeSpec {
    fn vscode() -> Self {
        Self {
            roaming_names: &["Code", "Code - Insiders", "VSCodium"],
            portable_env_vars: &["VSCODE_PORTABLE"],
            appdata_env_vars: &["VSCODE_APPDATA"],
            scoop_names: &["vscode", "vscode-portable", "vscode-insiders", "vscodium"],
            bin_names: &["code", "code-insiders", "codium"],
            reg_exact: &["code", "code - insiders", "codium"],
            reg_needles: &["visual studio code", "vscodium"],
        }
    }
    fn cursor() -> Self {
        Self {
            roaming_names: &["Cursor"],
            portable_env_vars: &["CURSOR_PORTABLE"],
            appdata_env_vars: &["CURSOR_APPDATA"],
            scoop_names: &["cursor"],
            bin_names: &["cursor"],
            reg_exact: &["cursor"],
            reg_needles: &["cursor "],
        }
    }
    fn windsurf() -> Self {
        Self {
            roaming_names: &["Windsurf"],
            portable_env_vars: &["WINDSURF_PORTABLE"],
            appdata_env_vars: &["WINDSURF_APPDATA"],
            scoop_names: &["windsurf"],
            bin_names: &["windsurf"],
            reg_exact: &["windsurf"],
            reg_needles: &["windsurf"],
        }
    }
    fn trae() -> Self {
        Self {
            roaming_names: &["Trae"],
            portable_env_vars: &["TRAE_PORTABLE"],
            appdata_env_vars: &["TRAE_APPDATA"],
            scoop_names: &["trae"],
            bin_names: &["trae"],
            reg_exact: &["trae"],
            reg_needles: &["trae "],
        }
    }
}

/// 단일 bin 디렉토리를 읽어 실행 파일 및 Scoop `.shim`을 인덱싱한다.
fn index_bin_dir(dir: &Path, map: &mut HashMap<String, Vec<PathBuf>>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for child in rd.flatten() {
        let Ok(ft) = child.file_type() else {
            continue;
        };
        if !ft.is_file() && !ft.is_symlink() {
            continue;
        }
        let path = child.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "exe" | "cmd" | "bat" | "ps1" | "shim" | "") {
            continue;
        }
        let Some(stem) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
        else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }
        if ext == "shim" {
            if let Some(target) = parse_scoop_shim(&path) {
                push_unique(map.entry(stem).or_default(), target);
            }
            continue;
        }
        push_unique(map.entry(stem).or_default(), path);
    }
}

/// Scoop `.shim` 파일에서 `path = ...` 실제 실행 경로를 추출한다.
fn parse_scoop_shim(shim_path: &Path) -> Option<PathBuf> {
    let txt = std::fs::read_to_string(shim_path).ok()?;
    for line in txt.lines() {
        let l = line.trim();
        if let Some((k, v)) = l.split_once('=') {
            if k.trim().eq_ignore_ascii_case("path") {
                let cleaned = clean_reg_path(v);
                if !cleaned.is_empty() {
                    return Some(PathBuf::from(cleaned));
                }
            }
        }
    }
    None
}

fn clean_reg_path(raw: &str) -> String {
    raw.trim().trim_matches('"').trim().to_string()
}

/// 레지스트리 `DisplayIcon` 값(`"C:\App\Foo.exe",0`)에서 실제 파일 경로만 추출.
fn strip_icon_index(raw: &str) -> String {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some((inside, _)) = rest.split_once('"') {
            return inside.trim().to_string();
        }
    }
    match s.rsplit_once(',') {
        Some((left, idx)) if idx.trim().parse::<i32>().is_ok() => left.trim().trim_matches('"').to_string(),
        _ => clean_reg_path(s),
    }
}

fn norm_key(p: &Path) -> String {
    let canonical = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = canonical.to_string_lossy().to_lowercase();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.replace('/', "\\").trim_end_matches('\\').to_string()
}

fn push_unique(vec: &mut Vec<PathBuf>, p: PathBuf) {
    let k = norm_key(&p);
    if !vec.iter().any(|x| norm_key(x) == k) {
        vec.push(p);
    }
}

/// 같은 폴더를 여러 탐지 경로(기본 경로 + 환경변수 + 포터블)로 중복 수집하지 않도록 제거.
fn dedup_sources(sources: Vec<Source>) -> Vec<Source> {
    let mut out = Vec::with_capacity(sources.len());
    let mut seen: HashSet<(String, u8)> = HashSet::new();
    for s in sources {
        let mode_tag = match s.mode {
            CollectMode::Children { .. } => 1,
            CollectMode::FilesExt { .. } => 2,
            CollectMode::WholeDir => 3,
        };
        let key = (norm_key(&s.root), mode_tag);
        if seen.insert(key) {
            out.push(s);
        }
    }
    out
}

fn add_hints(hints: &mut Vec<String>, label: &str, paths: &[PathBuf]) {
    for p in paths.iter().take(2) {
        let entry = format!("{label}: {}", p.display());
        if !hints.contains(&entry) {
            hints.push(entry);
        }
    }
}

// ---------------------------------------------------------------------------
// 경로 유틸
// ---------------------------------------------------------------------------

fn sandbox_home() -> Option<PathBuf> {
    std::env::var_os("SESSION_JANITOR_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    sandbox_home().or_else(dirs::home_dir)
}

fn roaming() -> Option<PathBuf> {
    sandbox_home()
        .map(|h| h.join("AppData").join("Roaming"))
        .or_else(dirs::data_dir)
}

fn local() -> Option<PathBuf> {
    sandbox_home()
        .map(|h| h.join("AppData").join("Local"))
        .or_else(dirs::data_local_dir)
}

/// 환경 변수에서 폴더 경로 읽기 (~ 접두어 지원).
fn env_dir(name: &str) -> Option<PathBuf> {
    let raw = std::env::var(name).ok()?;
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let p = if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        home()?.join(rest)
    } else if trimmed == "~" {
        home()?
    } else {
        PathBuf::from(trimmed)
    };
    p.is_dir().then_some(p)
}

// ---------------------------------------------------------------------------
// Source 생성 헬퍼 — 존재할 때만 Some
// ---------------------------------------------------------------------------

fn s_children(root: PathBuf, category: Category, label: &'static str, prefix: Option<&'static str>) -> Option<Source> {
    root.is_dir().then(|| Source { root, mode: CollectMode::Children { prefix }, category, label })
}

fn s_files(root: PathBuf, ext: &'static str, category: Category, label: &'static str, sidecar: bool) -> Option<Source> {
    root.is_dir().then(|| Source { root, mode: CollectMode::FilesExt { ext: Cow::Borrowed(ext), sidecar_dir: sidecar }, category, label })
}

fn s_dir(root: PathBuf, category: Category, label: &'static str) -> Option<Source> {
    root.is_dir().then(|| Source { root, mode: CollectMode::WholeDir, category, label })
}

/// Electron/Chromium 기반 데스크톱 앱의 공용 캐시 디렉토리 화이트리스트.
/// 대화 데이터(Local Storage, IndexedDB, Session Storage 등)는 절대 포함하지 않는다.
const ELECTRON_CACHE_SUBDIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "GPUPersistentCache",
    "GrShaderCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "ShaderCache",
    "blob_storage",
    "VideoDecodeStats",
    "Service Worker/CacheStorage",
    "Service Worker/ScriptCache",
];

fn electron_caches(app_root: PathBuf, extra: &[&str]) -> Vec<Source> {
    let mut v = Vec::new();
    for sub in ELECTRON_CACHE_SUBDIRS {
        let p = app_root.join(sub.replace('/', std::path::MAIN_SEPARATOR_STR));
        v.extend(s_dir(p, Category::Cache, "웹 캐시"));
    }
    for sub in extra {
        let p = app_root.join(sub.replace('/', std::path::MAIN_SEPARATOR_STR));
        v.extend(s_dir(p, Category::Cache, "로그/임시"));
    }
    v
}

// ---------------------------------------------------------------------------
// 도구별 소스 정의 (기본 경로 + 환경변수 + PATH + 레지스트리 + MSIX)
// ---------------------------------------------------------------------------

fn claude_code_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        roots.push(h.join(".claude"));
    }
    for var in ["CLAUDE_CONFIG_DIR", "CLAUDE_HOME"] {
        if let Some(p) = env_dir(var) {
            roots.push(p.clone());
            roots.push(p.join(".claude"));
        }
    }
    let bins = idx.find_bins(&["claude"]);
    add_hints(&mut hints, "PATH", &bins);
    for bin in &bins {
        if let Some(dir) = bin.parent() {
            roots.push(dir.join(".claude"));
            if let Some(parent) = dir.parent() {
                roots.push(parent.join(".claude"));
            }
        }
    }

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        v.extend(s_files(root.join("projects"), "jsonl", Category::Sessions, "대화 세션", true));
        v.extend(s_dir(root.join("debug"), Category::Cache, "디버그 로그"));
        v.extend(s_dir(root.join("shell-snapshots"), Category::Cache, "셸 스냅샷"));
        v.extend(s_dir(root.join("cache"), Category::Cache, "캐시"));
        v.extend(s_dir(root.join("paste-cache"), Category::Cache, "붙여넣기 캐시"));
        v.extend(s_dir(root.join("file-history"), Category::Cache, "되돌리기 히스토리"));
        v.extend(s_dir(root.join("session-env"), Category::Cache, "세션 환경"));
    }
    if let Some(l) = local() {
        v.extend(s_dir(l.join("claude-cli-nodejs"), Category::Cache, "CLI 임시 로그"));
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn claude_desktop_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut app_roots: Vec<PathBuf> = Vec::new();

    if let Some(r) = roaming() {
        app_roots.push(r.join("Claude"));
    }
    for pkg in idx.find_msix_dirs(&["claude_"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        app_roots.push(pkg.join("LocalCache/Roaming/Claude"));
        app_roots.push(pkg.join("LocalCache/Local/Claude"));
    }
    let reg = idx.find_reg_dirs(&["claude"], &["claude desktop", "claude "]);
    add_hints(&mut hints, "설치", &reg);

    for app in app_roots {
        if app.is_dir() {
            v.extend(s_children(app.join("scratch-workspaces"), Category::Sessions, "스크래치 워크스페이스", None));
            v.extend(s_children(app.join("claude-code-sessions"), Category::Sessions, "데스크톱 세션", None));
            v.extend(s_children(app.join("local-agent-mode-sessions"), Category::Sessions, "로컬 에이전트 세션", None));
            v.extend(electron_caches(
                app,
                &["logs", "pending-uploads", "downloads-under-way", "remote-file-download-parts", "sentry"],
            ));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn codex_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        roots.push(h.join(".codex"));
    }
    if let Some(p) = env_dir("CODEX_HOME") {
        roots.push(p);
    }
    let bins = idx.find_bins(&["codex"]);
    add_hints(&mut hints, "PATH", &bins);
    for pkg in idx.find_msix_dirs(&["openai.codex_"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        let cache_roaming = pkg.join("LocalCache/Roaming/Codex");
        if cache_roaming.is_dir() {
            v.extend(electron_caches(cache_roaming, &["logs"]));
        }
    }

    for root in roots {
        if root.is_dir() {
            v.extend(s_files(root.join("sessions"), "jsonl", Category::Sessions, "롤아웃 세션", false));
            v.extend(s_files(root.join("archived_sessions"), "jsonl", Category::Sessions, "보관 세션", false));
            v.extend(s_dir(root.join("cache"), Category::Cache, "캐시"));
            v.extend(s_dir(root.join("generated_images"), Category::Cache, "생성 이미지"));
            v.extend(s_dir(root.join("tmp"), Category::Cache, "임시 파일"));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn zcode_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        roots.push(h.join(".zcode"));
    }
    for var in ["ZCODE_HOME", "ZCODE_DATA_DIR"] {
        if let Some(p) = env_dir(var) {
            roots.push(p);
        }
    }
    let bins = idx.find_bins(&["zcode"]);
    add_hints(&mut hints, "PATH", &bins);
    let reg = idx.find_reg_dirs(&["zcode"], &["zcode"]);
    add_hints(&mut hints, "설치", &reg);

    for root in roots {
        if root.is_dir() {
            v.extend(s_children(root.join("workspace"), Category::Sessions, "세션 워크스페이스", None));
            v.extend(s_files(root.join("cli/rollout"), "jsonl", Category::Sessions, "세션 롤아웃", false));
            v.extend(s_children(root.join("cli/exec"), Category::Sessions, "세션 exec", Some("sess_")));
            v.extend(s_children(root.join("backup"), Category::Sessions, "세션 백업", Some("cli-")));
            v.extend(s_files(root.join("cli/log"), "jsonl", Category::Cache, "일일 로그", false));
            v.extend(s_dir(root.join("cli/image-cache"), Category::Cache, "이미지 캐시"));
            v.extend(s_dir(root.join("cli/video-cache"), Category::Cache, "비디오 캐시"));
            v.extend(s_dir(root.join("tmp"), Category::Cache, "임시 파일"));
        }
    }
    if let Some(r) = roaming() {
        let session = r.join("ZCode/session");
        if session.is_dir() {
            v.extend(electron_caches(session, &[]));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn opencode_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut share_roots: Vec<PathBuf> = Vec::new();
    let mut cache_roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        share_roots.push(h.join(".local/share/opencode"));
        cache_roots.push(h.join(".cache/opencode"));
    }
    if let Some(xdg_data) = env_dir("XDG_DATA_HOME") {
        share_roots.push(xdg_data.join("opencode"));
    }
    if let Some(xdg_cache) = env_dir("XDG_CACHE_HOME") {
        cache_roots.push(xdg_cache.join("opencode"));
    }
    for var in ["OPENCODE_DATA_DIR", "OPENCODE_HOME"] {
        if let Some(p) = env_dir(var) {
            share_roots.push(p);
        }
    }
    let bins = idx.find_bins(&["opencode"]);
    add_hints(&mut hints, "PATH", &bins);
    let reg = idx.find_reg_dirs(&["opencode"], &["opencode"]);
    add_hints(&mut hints, "설치", &reg);

    for share in share_roots {
        if share.is_dir() {
            let storage = share.join("storage");
            v.extend(s_children(storage.join("session"), Category::Sessions, "대화 세션", None));
            v.extend(s_files(storage.join("agent-usage-reminder"), "json", Category::Sessions, "세션 메타", false));
            v.extend(s_files(storage.join("directory-readme"), "json", Category::Sessions, "세션 메타", false));
            v.extend(s_children(share.join("tool-output"), Category::Sessions, "도구 출력", None));
            v.extend(s_files(share.join("log"), "log", Category::Cache, "로그", false));
        }
    }
    for cache in cache_roots {
        v.extend(s_dir(cache, Category::Cache, "캐시"));
    }
    if let Some(r) = roaming() {
        v.extend(s_dir(r.join("OpenCode/EBWebView"), Category::Cache, "웹뷰 캐시"));
    }
    if let Some(l) = local() {
        v.extend(s_dir(l.join("ai.opencode.desktop/logs"), Category::Cache, "데스크톱 로그"));
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn gemini_cli_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        roots.push(h.join(".gemini"));
    }
    for var in ["GEMINI_CLI_HOME", "GEMINI_HOME"] {
        if let Some(p) = env_dir(var) {
            roots.push(p.clone());
            roots.push(p.join(".gemini"));
        }
    }
    let bins = idx.find_bins(&["gemini"]);
    add_hints(&mut hints, "PATH", &bins);

    for g in roots {
        if g.is_dir() {
            v.extend(s_children(g.join("tmp"), Category::Sessions, "프로젝트 세션", None));
            v.extend(s_dir(g.join("history"), Category::Cache, "히스토리"));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn antigravity_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        roots.push(h.join(".gemini/antigravity-cli"));
    }
    for var in ["ANTIGRAVITY_HOME", "ANTIGRAVITY_DATA_DIR"] {
        if let Some(p) = env_dir(var) {
            roots.push(p);
        }
    }
    if let Some(p) = env_dir("GEMINI_CLI_HOME") {
        roots.push(p.join("antigravity-cli"));
        roots.push(p.join(".gemini/antigravity-cli"));
    }
    let bins = idx.find_bins(&["agy", "antigravity"]);
    add_hints(&mut hints, "PATH", &bins);
    let reg = idx.find_reg_dirs(&["antigravity"], &["antigravity"]);
    add_hints(&mut hints, "설치", &reg);

    for g in roots {
        if g.is_dir() {
            v.extend(s_children(g.join("brain"), Category::Sessions, "세션 브레인", None));
            v.extend(s_children(g.join("conversations"), Category::Sessions, "대화 세션", None));
            v.extend(s_dir(g.join("cache"), Category::Cache, "캐시"));
            v.extend(s_dir(g.join("annotations"), Category::Cache, "어노테이션"));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn deepseek_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut cli_roots: Vec<PathBuf> = Vec::new();

    if let Some(h) = home() {
        for cand in [".deepseekharness", ".deepseek", ".deepseek-cli"] {
            cli_roots.push(h.join(cand));
        }
    }
    for var in ["DEEPSEEK_HOME", "DEEPSEEK_CONFIG_DIR"] {
        if let Some(p) = env_dir(var) {
            cli_roots.push(p);
        }
    }
    let bins = idx.find_bins(&["deepseek", "deepseek-cli"]);
    add_hints(&mut hints, "PATH", &bins);
    let reg = idx.find_reg_dirs(&["deepseek"], &["deepseek"]);
    add_hints(&mut hints, "설치", &reg);

    for p in cli_roots {
        if p.is_dir() {
            v.extend(s_children(p.join("sessions"), Category::Sessions, "세션", None));
            v.extend(s_children(p.clone(), Category::Sessions, "세션", Some("sess")));
            v.extend(s_dir(p.join("cache"), Category::Cache, "캐시"));
        }
    }
    let mut app_roots = Vec::new();
    if let Some(r) = roaming() {
        app_roots.push(r.join("DeepSeek"));
    }
    if let Some(l) = local() {
        app_roots.push(l.join("DeepSeek"));
    }
    for pkg in idx.find_msix_dirs(&["deepseek"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        app_roots.push(pkg.join("LocalCache/Roaming/DeepSeek"));
    }
    for app in app_roots {
        if app.is_dir() {
            v.extend(electron_caches(app, &["logs"]));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn chatgpt_desktop_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut app_roots = Vec::new();

    if let Some(r) = roaming() {
        app_roots.push(r.join("ChatGPT"));
    }
    if let Some(l) = local() {
        app_roots.push(l.join("ChatGPT"));
    }
    for pkg in idx.find_msix_dirs(&["openai.chatgpt"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        app_roots.push(pkg.join("LocalCache/Roaming/ChatGPT"));
        app_roots.push(pkg.join("LocalCache/Local/ChatGPT"));
    }
    let reg = idx.find_reg_dirs(&["chatgpt"], &["chatgpt"]);
    add_hints(&mut hints, "설치", &reg);

    for app in app_roots {
        if app.is_dir() {
            v.extend(electron_caches(app, &["logs"]));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn gemini_desktop_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut app_roots = Vec::new();

    if let Some(r) = roaming() {
        app_roots.push(r.join("gemini"));
    }
    for pkg in idx.find_msix_dirs(&["google.gemini", "gemini_"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        app_roots.push(pkg.join("LocalCache/Roaming/gemini"));
    }
    let reg = idx.find_reg_dirs(&["gemini"], &["gemini"]);
    add_hints(&mut hints, "설치", &reg);

    for app in app_roots {
        if app.is_dir() {
            v.extend(electron_caches(app, &["logs"]));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn kimi_desktop_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    let mut app_roots = Vec::new();

    if let Some(r) = roaming() {
        app_roots.push(r.join("kimi-desktop"));
    }
    for pkg in idx.find_msix_dirs(&["kimi"]) {
        add_hints(&mut hints, "Store", std::slice::from_ref(&pkg));
        app_roots.push(pkg.join("LocalCache/Roaming/kimi-desktop"));
    }
    let reg = idx.find_reg_dirs(&["kimi", "kimi-desktop"], &["kimi"]);
    add_hints(&mut hints, "설치", &reg);

    for app in app_roots {
        if app.is_dir() {
            v.extend(electron_caches(app, &["logs"]));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

/// VS Code 계열 IDE 공용: workspaceStorage / 로컬 파일 히스토리 + 전자 캐시.
fn ide_sources_from_root(app_root: PathBuf) -> Vec<Source> {
    let mut v = Vec::new();
    v.extend(s_children(app_root.join("User/workspaceStorage"), Category::Sessions, "워크스페이스 캐시", None));
    v.extend(s_children(app_root.join("User/History"), Category::Sessions, "파일 히스토리", None));
    v.extend(electron_caches(app_root, &["logs"]));
    v
}

fn discover_ide(idx: &DiscoveryIndex, spec: IdeSpec) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();

    for root in idx.find_ide_user_data_roots(&spec) {
        v.extend(ide_sources_from_root(root));
    }
    let bins = idx.find_bins(spec.bin_names);
    add_hints(&mut hints, "PATH", &bins);
    let reg = idx.find_reg_dirs(spec.reg_exact, spec.reg_needles);
    add_hints(&mut hints, "설치", &reg);

    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn vscode_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    discover_ide(idx, IdeSpec::vscode())
}

fn cursor_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    discover_ide(idx, IdeSpec::cursor())
}

fn windsurf_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    discover_ide(idx, IdeSpec::windsurf())
}

fn trae_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    discover_ide(idx, IdeSpec::trae())
}

/// VS Code 계열 모든 감지된 IDE(Code, Insiders, VSCodium, Cursor, Windsurf, Trae, 포터블)의
/// 확장 작업(task) 폴더를 통합 탐지한다.
fn ext_tasks(idx: &DiscoveryIndex, ext_id: &str, name: &'static str) -> ToolDiscovery {
    let mut v = Vec::new();
    let mut hints = Vec::new();
    for user_data in &idx.ide_user_data_roots {
        let storage = user_data.join("User/globalStorage").join(ext_id);
        let tasks = storage.join("tasks");
        if tasks.is_dir() {
            v.extend(s_children(tasks, Category::Sessions, name, None));
        } else if storage.is_dir() {
            add_hints(&mut hints, "확장", std::slice::from_ref(&storage));
        }
    }
    ToolDiscovery { sources: dedup_sources(v), hints }
}

fn cline_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    ext_tasks(idx, "saoudrizwan.claude-dev", "작업 세션")
}

fn roo_code_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    ext_tasks(idx, "RooVeterinaryInc.roo-code", "작업 세션")
}

fn kilo_code_sources(idx: &DiscoveryIndex) -> ToolDiscovery {
    ext_tasks(idx, "kilocode.kilo-code", "작업 세션")
}

// ---------------------------------------------------------------------------
// 레지스트리
// ---------------------------------------------------------------------------

pub fn registry() -> Vec<ToolDef> {
    vec![
        ToolDef { id: "claude-code", name: "Claude Code (CLI)", kind: "CLI", build: claude_code_sources },
        ToolDef { id: "claude-desktop", name: "Claude Desktop", kind: "Desktop", build: claude_desktop_sources },
        ToolDef { id: "codex", name: "Codex CLI", kind: "CLI", build: codex_sources },
        ToolDef { id: "zcode", name: "ZCode", kind: "CLI", build: zcode_sources },
        ToolDef { id: "opencode", name: "OpenCode", kind: "CLI", build: opencode_sources },
        ToolDef { id: "gemini-cli", name: "Gemini CLI", kind: "CLI", build: gemini_cli_sources },
        ToolDef { id: "antigravity", name: "Antigravity CLI", kind: "CLI", build: antigravity_sources },
        ToolDef { id: "deepseek", name: "DeepSeek", kind: "CLI", build: deepseek_sources },
        ToolDef { id: "chatgpt-desktop", name: "ChatGPT Desktop", kind: "Desktop", build: chatgpt_desktop_sources },
        ToolDef { id: "gemini-desktop", name: "Gemini Desktop", kind: "Desktop", build: gemini_desktop_sources },
        ToolDef { id: "kimi-desktop", name: "Kimi Desktop", kind: "Desktop", build: kimi_desktop_sources },
        ToolDef { id: "vscode", name: "VS Code", kind: "IDE", build: vscode_sources },
        ToolDef { id: "cursor", name: "Cursor", kind: "IDE", build: cursor_sources },
        ToolDef { id: "windsurf", name: "Windsurf", kind: "IDE", build: windsurf_sources },
        ToolDef { id: "trae", name: "Trae", kind: "IDE", build: trae_sources },
        ToolDef { id: "cline", name: "Cline (VS Code)", kind: "Ext", build: cline_sources },
        ToolDef { id: "roo-code", name: "Roo Code (VS Code)", kind: "Ext", build: roo_code_sources },
        ToolDef { id: "kilo-code", name: "Kilo Code (VS Code)", kind: "Ext", build: kilo_code_sources },
    ]
}

/// 커스텀 소스를 Source로 변환.
fn custom_source_to_source(cs: &CustomSource) -> Option<Source> {
    let path = PathBuf::from(&cs.path);
    if !path.is_dir() {
        return None;
    }
    let pattern = cs.pattern.trim().to_string();
    let mode = if pattern.is_empty() || pattern == "children" {
        CollectMode::Children { prefix: None }
    } else if let Some(ext) = pattern.rsplit_once('*').and_then(|(_, e)| e.strip_prefix('.')) {
        let ext = ext.trim().to_ascii_lowercase();
        if ext.is_empty() {
            CollectMode::Children { prefix: None }
        } else {
            CollectMode::FilesExt {
                ext: Cow::Owned(ext),
                sidecar_dir: false,
            }
        }
    } else {
        CollectMode::Children { prefix: None }
    };
    Some(Source { root: path, mode, category: Category::Sessions, label: "지정 폴더" })
}

// ---------------------------------------------------------------------------
// 수집
// ---------------------------------------------------------------------------

/// 단일 소스에서 청소 대상 항목을 수집.
pub fn collect_source(
    src: &Source,
    tool_id: &str,
    tool_name: &str,
    settings: &Settings,
    now: SystemTime,
) -> Vec<SessionEntry> {
    let cutoff = settings.cutoff_duration();
    let mut out = Vec::new();

    // 캐시 수집이 꺼져 있으면 캐시 소스는 디스크 접근 없이 즉시 건너뜀
    if src.category == Category::Cache && !settings.include_caches {
        return out;
    }

    match &src.mode {
        CollectMode::Children { prefix } => {
            let rd = match std::fs::read_dir(&src.root) {
                Ok(rd) => rd,
                Err(_) => return out,
            };
            let mut items: Vec<(PathBuf, String, bool)> = Vec::new();
            for child in rd.flatten() {
                let name = child.file_name().to_string_lossy().into_owned();
                if let Some(pfx) = prefix {
                    if !name.starts_with(pfx) {
                        continue;
                    }
                }
                let is_dir = child.file_type().map(|t| t.is_dir()).unwrap_or(false);
                items.push((child.path(), name, is_dir));
            }
            if items.is_empty() {
                return out;
            }
            let measure_item = |(path, name, is_dir): &(PathBuf, String, bool)| -> Option<SessionEntry> {
                let (size, mtime) = match src.category {
                    Category::Sessions => measure_if_stale(path, cutoff, now)?,
                    Category::Cache => measure(path),
                };
                let age = now.duration_since(mtime).unwrap_or(Duration::ZERO).as_secs() / 86_400;
                Some(SessionEntry {
                    id: path.to_string_lossy().into_owned(),
                    tool: tool_id.to_string(),
                    tool_name: tool_name.to_string(),
                    label: format!("{} · {}", src.label, name),
                    path: path.clone(),
                    is_dir: *is_dir,
                    clean_contents: false,
                    extra_paths: Vec::new(),
                    size,
                    mtime,
                    age_days: age,
                    category: src.category,
                    git: None,
                })
            };

            let threads = scan_threads().min(items.len());
            if threads <= 1 || items.len() < 4 {
                for item in &items {
                    if let Some(e) = measure_item(item) {
                        out.push(e);
                    }
                }
            } else {
                let next_idx = AtomicUsize::new(0);
                let bag = Mutex::new(Vec::new());
                std::thread::scope(|s| {
                    for _ in 0..threads {
                        s.spawn(|| {
                            let mut local = Vec::new();
                            loop {
                                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                                if idx >= items.len() {
                                    break;
                                }
                                if let Some(e) = measure_item(&items[idx]) {
                                    local.push(e);
                                }
                            }
                            if !local.is_empty() {
                                bag.lock().unwrap().extend(local);
                            }
                        });
                    }
                });
                out = bag.into_inner().unwrap();
            }
        }
        CollectMode::FilesExt { ext, sidecar_dir } => {
            let ext_s = ext.as_ref();
            let walker = WalkDir::new(&src.root).follow_links(false).max_depth(8).into_iter();
            for entry in walker.flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                let name_ok = entry
                    .file_name()
                    .to_str()
                    .map(|n| n.rsplit('.').next().map(|e| e.eq_ignore_ascii_case(ext_s)).unwrap_or(false))
                    .unwrap_or(false);
                if !name_ok {
                    continue;
                }
                let path = entry.path().to_path_buf();
                let md = match entry.metadata() {
                    Ok(md) => md,
                    Err(_) => continue,
                };
                let mut size = md.len();
                let mut mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                if src.category == Category::Sessions && !is_stale(mtime, cutoff, now) {
                    continue;
                }
                let mut extra = Vec::new();
                if *sidecar_dir {
                    if let (Some(parent), Some(stem)) = (path.parent(), path.file_stem()) {
                        let sc = parent.join(stem);
                        if sc.is_dir() {
                            if src.category == Category::Sessions {
                                match measure_if_stale(&sc, cutoff, now) {
                                    Some((sz, mt)) => {
                                        size += sz;
                                        if mt > mtime {
                                            mtime = mt;
                                        }
                                        extra.push(sc);
                                    }
                                    None => continue,
                                }
                            } else {
                                let (sz, mt) = measure(&sc);
                                size += sz;
                                if mt > mtime {
                                    mtime = mt;
                                }
                                extra.push(sc);
                            }
                        }
                    }
                }
                let age = now.duration_since(mtime).unwrap_or(Duration::ZERO).as_secs() / 86_400;
                let label = match path.parent().and_then(|p| p.file_name()) {
                    Some(proj) if src.label == "대화 세션" => {
                        format!("{} · {}", proj.to_string_lossy(), path.file_stem().unwrap_or_default().to_string_lossy())
                    }
                    _ => path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
                };
                out.push(SessionEntry {
                    id: path.to_string_lossy().into_owned(),
                    tool: tool_id.to_string(),
                    tool_name: tool_name.to_string(),
                    label: format!("{} · {}", src.label, label),
                    path,
                    is_dir: false,
                    clean_contents: false,
                    extra_paths: extra,
                    size,
                    mtime,
                    age_days: age,
                    category: src.category,
                    git: None,
                });
            }
        }
        CollectMode::WholeDir => {
            if !src.root.is_dir() {
                return out;
            }
            let (size, mtime) = match src.category {
                Category::Sessions => match measure_if_stale(&src.root, cutoff, now) {
                    Some(v) => v,
                    None => return out,
                },
                Category::Cache => measure(&src.root),
            };
            if size == 0 {
                return out;
            }
            out.push(SessionEntry {
                id: src.root.to_string_lossy().into_owned(),
                tool: tool_id.to_string(),
                tool_name: tool_name.to_string(),
                label: format!("{} · {}", src.label, src.root.file_name().unwrap_or_default().to_string_lossy()),
                path: src.root.clone(),
                is_dir: true,
                clean_contents: true,
                extra_paths: Vec::new(),
                size,
                mtime,
                age_days: 0,
                category: src.category,
                git: None,
            });
        }
    }
    out
}

/// 스캔 병렬 스레드 수 (디스크 I/O 경합과 메모리 사용을 고려해 2~6으로 제한).
fn scan_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4)
}

/// 전체 스캔 실행: 5단계 통합 탐지 인덱스 + 감지된 도구 + 커스텀 소스를 병렬 수집.
/// 반환: (항목, 도구 정보, 오류)
pub fn run_scan(settings: &Settings) -> (Vec<SessionEntry>, Vec<ToolInfo>, Vec<String>) {
    let now = SystemTime::now();
    let idx = DiscoveryIndex::build();
    let mut tools = Vec::new();
    let errors = Vec::new();
    let mut tasks: Vec<(String, String, Source)> = Vec::new();

    for def in registry() {
        let disc = (def.build)(&idx);
        let has_sources = disc.sources.iter().any(|s| s.root.exists());
        let detected = has_sources || !disc.hints.is_empty();

        let mut display_roots: Vec<String> = disc
            .sources
            .iter()
            .map(|s| s.root.to_string_lossy().into_owned())
            .take(4)
            .collect();
        for h in &disc.hints {
            if display_roots.len() >= 5 {
                break;
            }
            if !display_roots.contains(h) {
                display_roots.push(h.clone());
            }
        }

        tools.push(ToolInfo {
            id: def.id.to_string(),
            name: def.name.to_string(),
            kind: def.kind.to_string(),
            detected,
            roots: display_roots,
        });
        if !has_sources || !settings.is_tool_enabled(def.id) {
            continue;
        }
        for src in disc.sources {
            if src.root.exists() {
                tasks.push((def.id.to_string(), def.name.to_string(), src));
            }
        }
    }

    // 사용자 지정 소스
    for (i, cs) in settings.custom_sources.iter().enumerate() {
        let tool_id = format!("custom-{i}");
        let tool_name = if cs.name.trim().is_empty() { "지정 폴더" } else { cs.name.trim() };
        if cs.enabled {
            if let Some(src) = custom_source_to_source(cs) {
                tasks.push((tool_id.clone(), tool_name.to_string(), src));
            }
        }
        tools.push(ToolInfo {
            id: tool_id,
            name: tool_name.to_string(),
            kind: "Custom".to_string(),
            detected: cs.path.trim().is_empty() || PathBuf::from(&cs.path).is_dir(),
            roots: vec![cs.path.clone()],
        });
    }

    let threads = scan_threads().min(tasks.len().max(1));
    let mut entries = if threads <= 1 || tasks.len() <= 1 {
        let mut v = Vec::new();
        for (tid, tname, src) in &tasks {
            v.extend(collect_source(src, tid, tname, settings, now));
        }
        v
    } else {
        let next_idx = AtomicUsize::new(0);
        let bag = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    let mut local = Vec::new();
                    loop {
                        let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                        if idx >= tasks.len() {
                            break;
                        }
                        let (tid, tname, src) = &tasks[idx];
                        local.extend(collect_source(src, tid, tname, settings, now));
                    }
                    if !local.is_empty() {
                        bag.lock().unwrap().extend(local);
                    }
                });
            }
        });
        bag.into_inner().unwrap()
    };

    // 큰 항목 우선 정렬
    entries.sort_by(|a, b| b.size.cmp(&a.size));
    // 폴더 세션의 git/GitHub 푸시 상태 검사
    crate::gitcheck::annotate(&mut entries, settings.git_check);
    (entries, tools, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_icon_index_forms() {
        assert_eq!(
            strip_icon_index(r#""C:\Program Files\Gemini\Gemini.exe",0"#),
            r"C:\Program Files\Gemini\Gemini.exe"
        );
        assert_eq!(
            strip_icon_index(r"C:\Users\x\AppData\Local\Programs\kimi-desktop\Kimi.exe,0"),
            r"C:\Users\x\AppData\Local\Programs\kimi-desktop\Kimi.exe"
        );
        assert_eq!(
            strip_icon_index(r"C:\App\foo.exe"),
            r"C:\App\foo.exe"
        );
    }

    #[test]
    fn parse_scoop_shim_extracts_target() {
        let dir = std::env::temp_dir().join(format!("sj-shim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("code.shim");
        std::fs::write(&shim, "path = \"D:\\Portable\\VSCode\\Code.exe\"\nargs = --flag\n").unwrap();
        let target = parse_scoop_shim(&shim).expect("shim 파싱 성공");
        assert_eq!(target, PathBuf::from(r"D:\Portable\VSCode\Code.exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn portable_ide_discovered_from_bin_dir() {
        let dir = std::env::temp_dir().join(format!("sj-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin_dir = dir.join("bin");
        let ws = dir.join("data/user-data/User/workspaceStorage/old-ws");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(bin_dir.join("code.cmd"), b"@echo off").unwrap();

        let mut idx = DiscoveryIndex::default();
        index_bin_dir(&bin_dir, &mut idx.path_bins);
        let roots = idx.find_ide_user_data_roots(&IdeSpec::vscode());
        let expected = dir.join("data/user-data");
        assert!(
            roots.iter().any(|r| norm_key(r) == norm_key(&expected)),
            "PATH의 bin/code.cmd에서 상위 data/user-data 포터블 루트 발견"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dedup_sources_removes_case_duplicates() {
        let dir = std::env::temp_dir().join(format!("sj-dedup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = Source {
            root: dir.clone(),
            mode: CollectMode::WholeDir,
            category: Category::Cache,
            label: "캐시",
        };
        let b = Source {
            root: PathBuf::from(dir.to_string_lossy().to_uppercase()),
            mode: CollectMode::WholeDir,
            category: Category::Cache,
            label: "캐시",
        };
        let deduped = dedup_sources(vec![a, b]);
        assert_eq!(deduped.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
