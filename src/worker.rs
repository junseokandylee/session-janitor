//! 백그라운드 워커: 매일 지정 시각(기본 새벽 4시) 자동 스캔,
//! 수동 스캔/삭제 명령 처리. 단일 스레드, 대기 시 recv_timeout이라 부하가 거의 없다.

use crate::detect;
use crate::model::{Category, FreedReport, GitState, HistoryRecord, Shared, SessionEntry};
use crate::settings::Settings;
use chrono::{Duration as ChronoDuration, Local};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

pub enum Cmd {
    Rescan,
    Delete { ids: Vec<String> },
    /// 설정(스캔 시각 등)이 바뀌었으므로 다음 실행 시각을 다시 계산
    Reconfigure,
    Shutdown,
}

/// 다음 실행 시각: 오늘(또는 내일)의 hour시 정각.
pub fn next_run_at(hour: u32, from: chrono::DateTime<Local>) -> chrono::DateTime<Local> {
    let mut day = from.date_naive();
    loop {
        if let Some(naive) = day.and_hms_opt(hour.clamp(0, 23), 0, 0) {
            if let Some(dt) = naive.and_local_timezone(Local).single() {
                if dt > from {
                    return dt;
                }
            }
        }
        match day.succ_opt() {
            Some(d) => day = d,
            None => return from + ChronoDuration::days(1),
        }
    }
}

pub fn spawn(
    shared: Arc<Mutex<Shared>>,
    settings: Arc<Mutex<Settings>>,
    rx: Receiver<Cmd>,
    notify: Sender<WorkerEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("janitor-worker".into())
        .spawn(move || {
            let started = Instant::now();
            let mut initial_scan_done = false;
            let hour0 = { settings.lock().unwrap().hour };
            let mut next_run = next_run_at(hour0, Local::now());
            shared.lock().unwrap().next_run = Some(next_run);

            let mut pending: Option<Cmd> = None;

            loop {
                // 예약 시각 도달 (PC가 잠자던 시간도 기상 후 즉시 실행)
                let now = Local::now();
                if now >= next_run {
                    // 스캔 완료를 보장한 뒤 최신 결과로 자동 정리/알림 수행
                    if do_scan_sync(&shared, &settings) {
                        run_auto_clean_and_notify(&shared, &settings);
                    }
                    let hour_now = settings.lock().unwrap().hour;
                    next_run = next_run_at(hour_now, Local::now());
                    shared.lock().unwrap().next_run = Some(next_run);
                    let _ = notify.send(WorkerEvent::AutoScanDone);
                }
                // 시작 45초 후 1회 예비 스캔 (UI가 먼저 열려 이미 스캔했다면 생략)
                if !initial_scan_done && started.elapsed() >= Duration::from_secs(45) {
                    initial_scan_done = true;
                    let already_scanned = shared.lock().unwrap().last_scan.is_some();
                    if !already_scanned && do_scan_sync(&shared, &settings) {
                        let _ = notify.send(WorkerEvent::ScanDone);
                    }
                }

                let cmd = match pending.take() {
                    Some(c) => c,
                    None => {
                        let until = (next_run - Local::now())
                            .to_std()
                            .unwrap_or(Duration::from_secs(5))
                            .min(Duration::from_secs(30));
                        match rx.recv_timeout(until) {
                            Ok(c) => c,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                };

                match cmd {
                    Cmd::Rescan => {
                        // 연속으로 쌓인 중복 Rescan 요청은 하나로 병합
                        while let Ok(next_cmd) = rx.try_recv() {
                            match next_cmd {
                                Cmd::Rescan => continue,
                                other => {
                                    pending = Some(other);
                                    break;
                                }
                            }
                        }
                        initial_scan_done = true;
                        if do_scan_sync(&shared, &settings) {
                            let _ = notify.send(WorkerEvent::ScanDone);
                        }
                    }
                    Cmd::Delete { ids } => {
                        do_delete(&shared, &settings, &ids, false);
                        let _ = notify.send(WorkerEvent::DeleteDone);
                    }
                    Cmd::Reconfigure => {
                        let hour_now = settings.lock().unwrap().hour;
                        next_run = next_run_at(hour_now, Local::now());
                        shared.lock().unwrap().next_run = Some(next_run);
                    }
                    Cmd::Shutdown => break,
                }
            }
        })
        .expect("워커 스레드 생성 실패")
}

pub enum WorkerEvent {
    ScanDone,
    AutoScanDone,
    DeleteDone,
}

/// 워커 스레드에서 스캔을 동기 완료한다 (내부 수집/Git 검사는 병렬 처리).
/// 이미 스캔 중이면 false를 반환한다.
fn do_scan_sync(shared: &Arc<Mutex<Shared>>, settings: &Arc<Mutex<Settings>>) -> bool {
    {
        let mut sh = shared.lock().unwrap();
        if sh.scanning {
            return false; // 이미 진행 중
        }
        sh.scanning = true;
    }
    let snap = settings.lock().unwrap().clone();
    let (entries, tools, errors) = detect::run_scan(&snap);
    {
        let mut sh = shared.lock().unwrap();
        sh.entries = entries;
        sh.tools = tools;
        sh.errors = errors;
        sh.last_scan = Some(SystemTime::now());
        sh.scanning = false;
        sh.last_freed = None;
    }
    true
}

fn do_delete(shared: &Arc<Mutex<Shared>>, settings: &Arc<Mutex<Settings>>, ids: &[String], auto: bool) {
    let use_trash = { settings.lock().unwrap().use_trash };
    let targets: Vec<SessionEntry> = {
        let sh = shared.lock().unwrap();
        let targets: Vec<SessionEntry> = sh
            .entries
            .iter()
            .filter(|e| ids.iter().any(|id| id == &e.id))
            .cloned()
            .collect();
        targets
    };
    if targets.is_empty() {
        return;
    }

    let mut freed = 0u64;
    let mut failed = 0usize;
    let mut ok_ids: Vec<String> = Vec::new();

    for entry in &targets {
        let mut any_ok = false;
        let mut all_failed = true;
        for path in entry.delete_targets() {
            let meta_is_dir = path.is_dir();
            let res: Result<(), std::io::Error> = if use_trash {
                trash::delete(&path)
                    .map_err(|e| std::io::Error::other(e.to_string()))
            } else if meta_is_dir {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match res {
                Ok(()) => {
                    any_ok = true;
                    all_failed = false;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // 이미 없음 — 성공으로 간주
                    all_failed = false;
                }
                Err(_) => {}
            }
        }
        if any_ok || !all_failed {
            freed += entry.size;
            ok_ids.push(entry.id.clone());
            if all_failed {
                failed += 1;
            }
        } else {
            failed += 1;
            let mut sh = shared.lock().unwrap();
            sh.errors.push(format!("삭제 실패: {}", entry.path.display()));
        }
    }

    let report = FreedReport {
        count: ok_ids.len(),
        bytes: freed,
        failed,
        used_trash: use_trash,
    };
    // 정리 기록 (history.jsonl)
    let method = format!(
        "{}{}",
        if auto { "자동 " } else { "" },
        if use_trash { "휴지통" } else { "삭제" }
    );
    let records: Vec<HistoryRecord> = targets
        .iter()
        .filter(|e| ok_ids.contains(&e.id))
        .map(|e| HistoryRecord {
            ts: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            tool: e.tool_name.clone(),
            label: e.label.clone(),
            path: e.path.to_string_lossy().into_owned(),
            size: e.size,
            method: method.clone(),
        })
        .collect();
    if let Err(err) = crate::model::append_history(&records) {
        let mut sh = shared.lock().unwrap();
        sh.errors.push(format!("정리 기록 저장 실패: {err}"));
    }

    let mut sh = shared.lock().unwrap();
    sh.entries.retain(|e| !ok_ids.contains(&e.id));
    sh.last_freed = Some(report);
}

/// 예약 스캔 직후: 자동 정리 실행 + (설정 시) 풍선 알림.
fn run_auto_clean_and_notify(shared: &Arc<Mutex<Shared>>, settings: &Arc<Mutex<Settings>>) {
    let snap = settings.lock().unwrap().clone();
    let mut freed_msg = String::new();
    if snap.auto_clean {
        let ids = {
            let sh = shared.lock().unwrap();
            auto_clean_ids(&sh.entries, &snap)
        };
        if !ids.is_empty() {
            do_delete(shared, settings, &ids, true);
            let sh = shared.lock().unwrap();
            if let Some(r) = &sh.last_freed {
                freed_msg = format!(" · 자동 정리 {}개 ({})", r.count, crate::model::human(r.bytes));
            }
        }
    }
    if snap.scheduled_notify {
        let body = {
            let sh = shared.lock().unwrap();
            let n = sh.entries.len();
            let bytes: u64 = sh.entries.iter().map(|e| e.size).sum();
            if n > 0 {
                format!("청소 대상 {}개 ({}){}", n, crate::model::human(bytes), freed_msg)
            } else {
                format!("청소 대상 없음{}", freed_msg)
            }
        };
        crate::notify::balloon_async("session-janitor 검사 완료".into(), body);
    }
}

/// 자동 정리 대상 선별 (순수 함수 — 안전 조건은 여기서만 관리).
/// 캐시 제외 · 📌 보호 제외 · git 폴더는 [푸시됨 + 커밋 0 + 원격 있음]만 ·
/// git 없는 파일 세션은 auto_clean_files가 켜진 경우에만.
fn auto_clean_ids(entries: &[SessionEntry], settings: &Settings) -> Vec<String> {
    if !settings.auto_clean {
        return Vec::new();
    }
    entries
        .iter()
        .filter(|e| {
            if e.category != Category::Sessions {
                return false;
            }
            if settings.is_protected(&e.id) {
                return false;
            }
            match &e.git {
                Some(g) => {
                    g.state != GitState::NotGit
                        && !g.is_risky()
                        && g.dirty_files.map(|d| d == 0).unwrap_or(false)
                }
                // git 검사가 꺼져 있으면 폴더도 검증 불가 → 파일 세션만 옵트인 시 포함
                None => !e.is_dir && settings.auto_clean_files,
            }
        })
        .map(|e| e.id.clone())
        .collect()
}

/// CLI(--scan)에서도 같은 포맷을 쓰기 위한 텍스트 요약.
pub fn summarize_scan(entries: &[SessionEntry]) -> String {
    let total: u64 = entries.iter().map(|e| e.size).sum();
    let mut by_tool: Vec<(String, usize, u64)> = Vec::new();
    for e in entries {
        let slot = by_tool.iter_mut().find(|(t, _, _)| *t == e.tool_name);
        match slot {
            Some((_, n, b)) => {
                *n += 1;
                *b += e.size;
            }
            None => by_tool.push((e.tool_name.clone(), 1, e.size)),
        }
    }
    by_tool.sort_by(|a, b| b.2.cmp(&a.2));
    let mut out = String::new();
    out.push_str(&format!(
        "감지된 청소 대상: {}개 항목 · 예상 확보 용량 {}\n",
        entries.len(),
        crate::model::human(total)
    ));
    for (name, n, b) in &by_tool {
        out.push_str(&format!("  - {name}: {n}개 · {}\n", crate::model::human(*b)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, SessionEntry};
    use std::path::PathBuf;

    fn entry_at(path: &PathBuf, size: u64, clean_contents: bool) -> SessionEntry {
        SessionEntry {
            id: path.to_string_lossy().into_owned(),
            tool: "test".into(),
            tool_name: "Test".into(),
            label: "테스트".into(),
            path: path.clone(),
            is_dir: clean_contents,
            clean_contents,
            extra_paths: Vec::new(),
            size,
            mtime: SystemTime::now(),
            age_days: 0,
            category: Category::Sessions,
            git: None,
        }
    }

    #[test]
    fn delete_removes_file_and_reports_freed() {
        let dir = std::env::temp_dir().join(format!("sj-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("old-session.jsonl");
        std::fs::write(&f, vec![b'x'; 400]).unwrap();

        let shared = Arc::new(Mutex::new(Shared::default()));
        shared.lock().unwrap().entries.push(entry_at(&f, 400, false));
        let settings = Arc::new(Mutex::new(Settings::default()));

        do_delete(&shared, &settings, &[f.to_string_lossy().into_owned()], false);

        assert!(!f.exists(), "파일이 삭제되어야 한다");
        let sh = shared.lock().unwrap();
        let rep = sh.last_freed.as_ref().expect("삭제 보고 존재");
        assert_eq!(rep.count, 1);
        assert_eq!(rep.bytes, 400);
        assert_eq!(rep.failed, 0);
        assert!(sh.entries.is_empty(), "삭제된 항목은 목록에서 제거");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_contents_deletes_children_but_keeps_dir() {
        let dir = std::env::temp_dir().join(format!("sj-cache-{}", std::process::id()));
        let inner = dir.join("Cache_Data");
        std::fs::create_dir_all(&inner).unwrap();
        let f = inner.join("blob.bin");
        std::fs::write(&f, vec![b'y'; 1000]).unwrap();

        let shared = Arc::new(Mutex::new(Shared::default()));
        shared.lock().unwrap().entries.push(entry_at(&dir, 1000, true));
        let settings = Arc::new(Mutex::new(Settings::default()));

        do_delete(&shared, &settings, &[dir.to_string_lossy().into_owned()], false);

        assert!(!f.exists(), "내용물은 삭제");
        assert!(dir.is_dir(), "캐시 폴더 자체는 유지");
        let sh = shared.lock().unwrap();
        assert_eq!(sh.last_freed.as_ref().unwrap().bytes, 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_missing_file_counts_as_success() {
        let ghost = PathBuf::from(format!("C:/nonexistent-sj-{}/gone.jsonl", std::process::id()));
        let shared = Arc::new(Mutex::new(Shared::default()));
        shared.lock().unwrap().entries.push(entry_at(&ghost, 5, false));
        let settings = Arc::new(Mutex::new(Settings::default()));
        do_delete(&shared, &settings, &[ghost.to_string_lossy().into_owned()], false);
        let sh = shared.lock().unwrap();
        let rep = sh.last_freed.as_ref().unwrap();
        assert_eq!(rep.failed, 0, "이미 없는 파일은 실패로 세지 않는다");
        assert_eq!(rep.count, 1);
    }

    #[test]
    fn next_run_scheduling() {
        use chrono::TimeZone;
        let late = Local.with_ymd_and_hms(2026, 12, 26, 11, 0, 0).unwrap();
        assert_eq!(
            next_run_at(4, late),
            Local.with_ymd_and_hms(2026, 12, 27, 4, 0, 0).unwrap(),
            "지났으면 다음 날 새벽 4시"
        );
        let early = Local.with_ymd_and_hms(2026, 12, 26, 3, 30, 0).unwrap();
        assert_eq!(
            next_run_at(4, early),
            Local.with_ymd_and_hms(2026, 12, 26, 4, 0, 0).unwrap(),
            "아직 안 됐으면 오늘 새벽 4시"
        );
        let exactly = Local.with_ymd_and_hms(2026, 12, 26, 4, 0, 0).unwrap();
        assert_eq!(
            next_run_at(4, exactly),
            Local.with_ymd_and_hms(2026, 12, 27, 4, 0, 0).unwrap(),
            "정각이면 다음 날 (중복 실행 방지)"
        );
    }

    #[test]
    fn settings_default_is_30days_4am() {
        let s = Settings::default();
        assert_eq!(s.days, 30);
        assert_eq!(s.hour, 4);
        assert_eq!(s.cutoff_duration(), Duration::from_secs(30 * 86_400));
    }

    use crate::model::{GitInfo, GitState};

    fn entry(id: &str, category: Category, is_dir: bool, git: Option<GitInfo>) -> SessionEntry {
        SessionEntry {
            id: id.into(),
            tool: "t".into(),
            tool_name: "T".into(),
            label: "l".into(),
            path: id.into(),
            is_dir,
            clean_contents: false,
            extra_paths: Vec::new(),
            size: 1,
            mtime: SystemTime::UNIX_EPOCH,
            age_days: 99,
            category,
            git,
        }
    }

    #[test]
    fn auto_clean_only_safe_items() {
        let pushed = GitInfo {
            state: GitState::Pushed,
            dirty_files: Some(0),
            branch: "main".into(),
            remote_url: "https://x".into(),
            repos: 1,
        };
        let risky = GitInfo {
            state: GitState::Ahead { ahead: 2 },
            dirty_files: Some(3),
            branch: "main".into(),
            remote_url: String::new(),
            repos: 1,
        };
        let not_git = GitInfo::not_git();

        let mut s = Settings::default();
        // 자동 정리 꺼짐 → 아무것도 없음
        let entries = vec![entry("a", Category::Sessions, true, Some(pushed.clone()))];
        assert!(auto_clean_ids(&entries, &s).is_empty());

        s.auto_clean = true;
        let entries = vec![
            entry("/pushed", Category::Sessions, true, Some(pushed.clone())),      // 포함
            entry("/risky", Category::Sessions, true, Some(risky.clone())),        // 미푸시 → 제외
            entry("/notgit", Category::Sessions, true, Some(not_git.clone())),     // 저장소 없음 → 제외
            entry("/cache", Category::Cache, true, Some(pushed.clone())),          // 캐시 → 제외
            entry("/file.jsonl", Category::Sessions, false, None),                 // 파일 → 기본 제외
            entry("/nofolder", Category::Sessions, true, None),                    // 검증 못한 폴더 → 제외
        ];
        let ids = auto_clean_ids(&entries, &s);
        assert_eq!(ids, vec!["/pushed"]);

        // 파일 세션 포함 옵션
        s.auto_clean_files = true;
        let ids = auto_clean_ids(&entries, &s);
        assert_eq!(ids, vec!["/pushed", "/file.jsonl"]);

        // 📌 보호 중이면 제외
        s.set_protected("/pushed", true);
        let ids = auto_clean_ids(&entries, &s);
        assert_eq!(ids, vec!["/file.jsonl"]);
    }
}
