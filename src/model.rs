//! 공용 데이터 모델: 세션 항목, 스캔 결과 공유 상태, 표시 유틸리티.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 항목 종류: 실제 대화/작업 세션 또는 앱 캐시.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Category {
    Sessions,
    Cache,
}

impl Category {
    #[allow(dead_code)]
    pub fn label_ko(&self) -> &'static str {
        match self {
            Category::Sessions => "세션",
            Category::Cache => "캐시",
        }
    }
}

/// 폴더 세션의 git/GitHub 푸시 상태 판정 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum GitState {
    /// git 저장소 아님
    NotGit,
    /// 원격 저장소가 설정되지 않음 (GitHub 어디에도 없음)
    NoRemote,
    /// 로컬 HEAD == 원격 브랜치 (모두 푸시됨)
    Pushed,
    /// 푸시되지 않은 커밋 존재 (ahead=0이면 개수 미확인)
    Ahead { ahead: u32 },
    /// 로컬과 원격이 분기됨
    Diverged { ahead: u32, behind: u32 },
    /// 판정 불가 (손상된 ref 등)
    Unknown,
}

/// 배지 색조.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum GitTone {
    Good,
    Warn,
    Risk,
    Bad,
    Neutral,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitInfo {
    pub state: GitState,
    /// 커밋되지 않은 변경 파일 수 (None = 검사 안 함/실패)
    pub dirty_files: Option<u32>,
    pub branch: String,
    pub remote_url: String,
    /// 항목 안에서 발견된 저장소 수 (집계 대상)
    pub repos: u32,
}

impl GitInfo {
    pub fn not_git() -> GitInfo {
        GitInfo {
            state: GitState::NotGit,
            dirty_files: None,
            branch: String::new(),
            remote_url: String::new(),
            repos: 0,
        }
    }

    pub fn tone(&self) -> GitTone {
        match self.state {
            GitState::NotGit | GitState::Unknown => GitTone::Neutral,
            GitState::Pushed => match self.dirty_files {
                Some(n) if n > 0 => GitTone::Warn,
                _ => GitTone::Good,
            },
            GitState::NoRemote => GitTone::Warn,
            GitState::Ahead { .. } => GitTone::Risk,
            GitState::Diverged { .. } => GitTone::Bad,
        }
    }

    pub fn label(&self) -> String {
        let dirty = self.dirty_files.unwrap_or(0);
        match self.state {
            GitState::NotGit => "—".to_string(),
            GitState::Unknown => "?".to_string(),
            GitState::NoRemote => "원격 없음".to_string(),
            GitState::Pushed => {
                if dirty > 0 {
                    format!("커밋 안 됨 {dirty}")
                } else {
                    "✓ 푸시됨".to_string()
                }
            }
            GitState::Ahead { ahead } => {
                let a = if ahead > 0 {
                    format!("↑{ahead}")
                } else {
                    "↑".to_string()
                };
                if dirty > 0 {
                    format!("{a} 미푸시 ●{dirty}")
                } else {
                    format!("{a} 미푸시")
                }
            }
            GitState::Diverged { .. } => {
                if dirty > 0 {
                    format!("⇅ 분기 ●{dirty}")
                } else {
                    "⇅ 분기".to_string()
                }
            }
        }
    }

    /// GitHub에 안전하게 백업돼 있지 않은(삭제 위험) 상태인가.
    pub fn is_risky(&self) -> bool {
        matches!(
            self.state,
            GitState::NoRemote | GitState::Ahead { .. } | GitState::Diverged { .. }
        ) || self.dirty_files.map(|d| d > 0).unwrap_or(false)
    }

    pub fn tooltip(&self) -> String {
        if self.state == GitState::NotGit {
            return "git 저장소 없음".to_string();
        }
        let mut s = format!(
            "브랜치: {}\n원격: {}\n상태: {}",
            if self.branch.is_empty() { "?" } else { &self.branch },
            if self.remote_url.is_empty() { "없음" } else { &self.remote_url },
            self.label()
        );
        match self.state {
            GitState::NoRemote => s.push_str(
                "\nGitHub 원격이 없습니다 — 이 폴더의 내용은 어디에도 백업돼 있지 않습니다",
            ),
            GitState::Ahead { ahead } if ahead > 0 => {
                s.push_str("\n푸시되지 않은 커밋이 있습니다")
            }
            GitState::Ahead { .. } => {
                s.push_str("\n커밋/푸시되지 않은 변경이 있습니다 (새 저장소일 수 있음)")
            }
            GitState::Diverged { ahead, behind } => s.push_str(&format!(
                "\n로컬 ↑{ahead} / 원격 ↓{behind} — 푸시 전 pull·rebase가 필요합니다"
            )),
            _ => {}
        }
        match self.dirty_files {
            Some(n) if n > 0 => s.push_str(&format!("\n커밋 안 된 변경 파일 {n}개")),
            None => s.push_str("\n(git CLI 미설치 또는 실패 — 커밋 안 된 변경은 미확인)"),
            _ => {}
        }
        if self.repos > 1 {
            s.push_str(&format!("\n(하위 저장소 {}개 집계)", self.repos));
        }
        s
    }
}

/// 목록에 표시되는 개별 청소 대상 항목(세션 파일/폴더 또는 캐시 폴더).
#[derive(Debug, Clone, Serialize)]
pub struct SessionEntry {
    /// 고유 id = 전체 경로 문자열
    pub id: String,
    /// 도구 식별자 (예: "claude-code")
    pub tool: String,
    /// 도구 표시 이름 (예: "Claude Code")
    pub tool_name: String,
    /// 목록에 표시되는 라벨(프로젝트/세션/캐시 이름)
    pub label: String,
    /// 삭제 대상 경로
    pub path: PathBuf,
    pub is_dir: bool,
    /// true면 폴더 자체가 아니라 폴더 "내용물"만 삭제 (캐시 폴더 유지)
    pub clean_contents: bool,
    /// 추가로 함께 삭제할 경로 (예: claude의 세션 이름과 같은 sidecar 폴더)
    pub extra_paths: Vec<PathBuf>,
    /// 삭제 시 확보될 것으로 예상되는 바이트 수
    pub size: u64,
    /// 마지막 수정 시각 (폴더면 내부 최대 mtime)
    pub mtime: SystemTime,
    /// 미사용 일수
    pub age_days: u64,
    pub category: Category,
    /// 폴더 세션의 git/GitHub 상태 (파일·캐시 항목은 None)
    pub git: Option<GitInfo>,
}

impl SessionEntry {
    /// 실제 삭제 대상 경로 목록
    pub fn delete_targets(&self) -> Vec<PathBuf> {
        if self.clean_contents {
            let mut v = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&self.path) {
                for c in rd.flatten() {
                    v.push(c.path());
                }
            }
            v
        } else {
            let mut v = vec![self.path.clone()];
            v.extend(self.extra_paths.iter().cloned());
            v
        }
    }
}

/// 감지된 도구 정보(설정 화면 표시용).
#[derive(Debug, Clone, Serialize)]
pub struct ToolInfo {
    pub id: String,
    pub name: String,
    /// "CLI" | "Desktop" | "IDE" | "Ext" | "Custom"
    pub kind: String,
    pub detected: bool,
    pub roots: Vec<String>,
}

/// 삭제 실행 결과 보고.
#[derive(Debug, Clone, Serialize)]
pub struct FreedReport {
    pub count: usize,
    pub bytes: u64,
    pub failed: usize,
    pub used_trash: bool,
}

/// UI와 워커 스레드가 공유하는 스캔 상태.
#[derive(Default)]
pub struct Shared {
    pub scanning: bool,
    pub last_scan: Option<SystemTime>,
    pub entries: Vec<SessionEntry>,
    pub tools: Vec<ToolInfo>,
    pub errors: Vec<String>,
    pub last_freed: Option<FreedReport>,
    /// 다음 예정 자동 실행 시각 (Local)
    pub next_run: Option<chrono::DateTime<chrono::Local>>,
}

/// 바이트 수를 사람이 읽는 형태로.
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0usize;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.1} {}", v, UNITS[u])
    }
}

/// SystemTime을 "YYYY-MM-DD HH:MM" 형태로.
pub fn fmt_time(t: SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%Y-%m-%d %H:%M").to_string()
}

/// 안전한 재귀 측정: 경로의 총 크기와 최대 mtime을 한 번의 순회로 계산.
/// 심볼릭 링크는 따라가지 않고, 깊이는 20으로 제한한다.
/// (용량 정확도가 우선 — node_modules 등도 실제 삭제 시 확보되므로 모두 센다)
pub fn measure(path: &Path) -> (u64, SystemTime) {
    let md = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return (0, SystemTime::UNIX_EPOCH),
    };
    let latest = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    if md.is_file() {
        return (md.len(), latest);
    }
    if md.file_type().is_symlink() {
        return (0, latest);
    }
    let mut size = 0u64;
    let mut max_mtime = latest;
    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .max_depth(20)
        .into_iter();
    for entry in walker.flatten() {
        if entry.file_type().is_file() {
            if let Ok(emd) = entry.metadata() {
                size += emd.len();
                if let Ok(m) = emd.modified() {
                    if m > max_mtime {
                        max_mtime = m;
                    }
                }
            }
        }
    }
    (size, max_mtime)
}

/// 미사용(stale) 항목만 빠르게 측정한다.
/// 순회 중 기준 기간(`cutoff`) 이내에 수정된 파일/폴더를 발견하는 즉시 중단하여
/// 활성 워크스페이스(대규모 node_modules/target 등)를 스킵한다.
pub fn measure_if_stale(path: &Path, cutoff: Duration, now: SystemTime) -> Option<(u64, SystemTime)> {
    let md = std::fs::symlink_metadata(path).ok()?;
    let root_mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    if !is_stale(root_mtime, cutoff, now) {
        return None;
    }
    if md.is_file() {
        return Some((md.len(), root_mtime));
    }
    if md.file_type().is_symlink() {
        return Some((0, root_mtime));
    }
    let mut size = 0u64;
    let mut max_mtime = root_mtime;
    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .max_depth(20)
        .into_iter();
    for entry in walker.flatten() {
        let ft = entry.file_type();
        if ft.is_file() {
            if let Ok(emd) = entry.metadata() {
                if let Ok(m) = emd.modified() {
                    if !is_stale(m, cutoff, now) {
                        return None;
                    }
                    if m > max_mtime {
                        max_mtime = m;
                    }
                }
                size += emd.len();
            }
        }
    }
    Some((size, max_mtime))
}

/// 안전 정리 추천 대상인가 (UI "안전 항목 선택" 및 필터에서 공통 사용).
/// - 캐시 항목: 화이트리스트 캐시이므로 안전
/// - 세션 항목:
///   - git 저장소 폴더: 푸시됨 + 커밋 안 된 변경 0개 + 원격 있음
///   - git이 없는 일반 파일 세션(jsonl 등): 미사용 기간이 지난 대화 로그이므로 안전
///   - git이 없는 폴더(원격/백업 확인 불가): 주의 필요 → 추천에서 제외
pub fn is_safe_recommended(e: &SessionEntry) -> bool {
    match e.category {
        Category::Cache => true,
        Category::Sessions => match &e.git {
            Some(g) => {
                g.state != GitState::NotGit
                    && !g.is_risky()
                    && g.dirty_files.map(|d| d == 0).unwrap_or(false)
            }
            None => !e.is_dir,
        },
    }
}

/// 미사용 판정: mtime이 cutoff보다 오래됐는가.
pub fn is_stale(mtime: SystemTime, cutoff: Duration, now: SystemTime) -> bool {
    match now.duration_since(mtime) {
        Ok(d) => d >= cutoff,
        Err(_) => false, // 미래 mtime은 제외
    }
}

// ---------------------------------------------------------------------------
// 정리 기록 (history.jsonl)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct HistoryRecord {
    /// "YYYY-MM-DD HH:MM:SS"
    pub ts: String,
    pub tool: String,
    pub label: String,
    pub path: String,
    pub size: u64,
    /// "삭제" | "휴지통" | "자동 삭제" | "자동 휴지통"
    pub method: String,
}

pub fn history_path() -> Option<PathBuf> {
    let base = std::env::var_os("SESSION_JANITOR_HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join("AppData").join("Roaming"))
        .or_else(dirs::config_dir)?;
    Some(base.join("session-janitor").join("history.jsonl"))
}

/// 기록을 JSONL 파일 끝에 추가한다.
pub fn append_history(records: &[HistoryRecord]) -> Result<(), String> {
    match history_path() {
        Some(p) => append_history_to(&p, records),
        None => Err("기록 경로를 확인할 수 없습니다".into()),
    }
}

fn append_history_to(path: &Path, records: &[HistoryRecord]) -> Result<(), String> {
    if records.is_empty() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("폴더 생성 실패: {e}"))?;
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("기록 파일 열기 실패: {e}"))?;
    for r in records {
        let line = serde_json::to_string(r).map_err(|e| format!("직렬화 실패: {e}"))?;
        writeln!(f, "{line}").map_err(|e| format!("기록 쓰기 실패: {e}"))?;
    }
    Ok(())
}

/// 기록 전체를 읽는다. (손상된 줄은 건너뜀)
pub fn read_history() -> Vec<HistoryRecord> {
    match history_path() {
        Some(p) => read_history_from(&p),
        None => Vec::new(),
    }
}

fn read_history_from(path: &Path) -> Vec<HistoryRecord> {
    let Ok(txt) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    txt.lines()
        .filter_map(|l| serde_json::from_str::<HistoryRecord>(l).ok())
        .collect()
}

#[cfg(test)]
mod history_tests {
    use super::*;

    fn sample(n: usize, method: &str) -> HistoryRecord {
        HistoryRecord {
            ts: "2026-12-26 04:00:00".into(),
            tool: "zcode".into(),
            label: format!("세션 워크스페이스 draft-{n}"),
            path: format!("/x/draft-{n}"),
            size: 1234 * n as u64,
            method: method.into(),
        }
    }

    #[test]
    fn history_append_and_read_roundtrip() {
        let path = std::env::temp_dir().join(format!("sj-history-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        append_history_to(&path, &[sample(1, "자동 삭제"), sample(2, "휴지통")]).unwrap();
        append_history_to(&path, &[sample(3, "삭제")]).unwrap();
        let read = read_history_from(&path);
        assert_eq!(read.len(), 3);
        assert_eq!(read[0].method, "자동 삭제");
        assert_eq!(read[2].size, 3702);

        // 손상된 줄이 있어도 파싱은 계속된다
        std::fs::write(&path, "broken-line\n").unwrap();
        append_history_to(&path, &[sample(9, "삭제")]).unwrap();
        let read = read_history_from(&path);
        assert_eq!(read.len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn measure_if_stale_short_circuits_fresh_dir() {
        let dir = std::env::temp_dir().join(format!("sj-stale-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fresh.txt"), b"12345").unwrap();
        let now = SystemTime::now();
        // 방금 만든 폴더는 30일 기준에서 즉시 None
        assert!(measure_if_stale(&dir, Duration::from_secs(30 * 86_400), now).is_none());
        // 기준 0초이면 측정됨
        let res = measure_if_stale(&dir, Duration::ZERO, now).expect("0초 기준은 통과");
        assert_eq!(res.0, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
