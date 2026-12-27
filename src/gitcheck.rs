//! 세션 폴더의 git/GitHub 푸시 상태 검사.
//!
//! - tier1 (항상, 프로세스 실행 없음): `.git`의 HEAD / refs / packed-refs / config를
//!   직접 읽어 로컬 HEAD와 `refs/remotes/origin/<branch>`를 비교한다.
//! - tier2 (git CLI가 있을 때, 예산·타임아웃 제한): `rev-list --count`로 미푸시/
//!   분기 커밋 수를, `status --porcelain`로 커밋 안 된 변경 파일 수를 집계한다.
//! - 저장소는 항목 폴더의 루트/1depth/2depth에서 탐색하고(최대 8개) 최악 상태로 집계한다.

use crate::model::{GitInfo, GitState, SessionEntry};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_TIER2: usize = 64;
const MAX_CAPTURE_BYTES: usize = 4 * 1024 * 1024;
const STATUS_TIMEOUT: Duration = Duration::from_secs(25);
const REVLIST_TIMEOUT: Duration = Duration::from_secs(10);
const GIT_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// 저장소 탐색 깊이 (루트 = 0)
const REPO_SCAN_DEPTH: usize = 2;
/// 항목당 저장소 수 상한
const MAX_REPOS: usize = 8;
const JUNK_DIRS: [&str; 10] = [
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    "vendor",
    ".git",
    "dist",
    "build",
    ".cargo",
];

/// 스캔 결과에 git 상태를 채워 넣는다 (폴더 항목만, 병렬 처리).
pub fn annotate(entries: &mut [SessionEntry], enabled: bool) {
    if !enabled {
        return;
    }
    let targets: Vec<(usize, PathBuf)> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.is_dir && !e.clean_contents)
        .map(|(i, e)| (i, e.path.clone()))
        .collect();
    if targets.is_empty() {
        return;
    }

    let git_ok = git_available();
    let budget = AtomicUsize::new(MAX_TIER2);
    let next_idx = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, GitInfo)>> = Mutex::new(Vec::with_capacity(targets.len()));

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 6))
        .unwrap_or(4)
        .min(targets.len());

    let inspect_entry = |path: &Path| -> GitInfo {
        let workdirs = find_repos(path);
        if workdirs.is_empty() {
            return GitInfo::not_git();
        }
        let mut per: Vec<GitInfo> = Vec::with_capacity(workdirs.len());
        for wd in &workdirs {
            let mut info = inspect_repo_tier1(wd);
            if git_ok && try_take_budget(&budget) {
                refine_tier2(wd, &mut info);
            }
            per.push(info);
        }
        aggregate(per)
    };

    if threads <= 1 || targets.len() < 2 {
        for (idx, path) in &targets {
            entries[*idx].git = Some(inspect_entry(path));
        }
        return;
    }

    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut local = Vec::new();
                loop {
                    let t = next_idx.fetch_add(1, Ordering::Relaxed);
                    if t >= targets.len() {
                        break;
                    }
                    let (idx, ref path) = targets[t];
                    local.push((idx, inspect_entry(path)));
                }
                if !local.is_empty() {
                    results.lock().unwrap().extend(local);
                }
            });
        }
    });

    for (idx, info) in results.into_inner().unwrap() {
        entries[idx].git = Some(info);
    }
}

fn try_take_budget(budget: &AtomicUsize) -> bool {
    budget
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |b| b.checked_sub(1))
        .is_ok()
}

// ---------------------------------------------------------------------------
// 저장소 탐색
// ---------------------------------------------------------------------------

fn is_repo(p: &Path) -> bool {
    let g = p.join(".git");
    g.is_dir() || g.is_file()
}

fn find_repos(root: &Path) -> Vec<PathBuf> {
    if is_repo(root) {
        return vec![root.to_path_buf()];
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out.truncate(MAX_REPOS);
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > REPO_SCAN_DEPTH || out.len() >= MAX_REPOS {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for c in rd.flatten() {
        let is_real_dir = c.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if !is_real_dir {
            continue;
        }
        let p = c.path();
        let name = c.file_name().to_string_lossy().to_lowercase();
        if JUNK_DIRS.contains(&name.as_str()) {
            continue;
        }
        if is_repo(&p) {
            out.push(p);
        } else {
            walk(&p, depth + 1, out);
        }
    }
}

/// worktree의 실제 .git 디렉토리 (서브모듈/워크트리의 `.git` 파일 지원).
fn gitdir_of(workdir: &Path) -> Option<PathBuf> {
    let g = workdir.join(".git");
    if g.is_dir() {
        return Some(g);
    }
    if g.is_file() {
        let txt = std::fs::read_to_string(&g).ok()?;
        let line = txt.lines().next()?.trim();
        let target = line.strip_prefix("gitdir:")?.trim();
        let p = PathBuf::from(target);
        return Some(if p.is_absolute() { p } else { workdir.join(p) });
    }
    None
}

// ---------------------------------------------------------------------------
// tier1: 파일 직접 파싱
// ---------------------------------------------------------------------------

/// HEAD 내용 파싱 → (브랜치 표시명, ref 이름 또는 SHA).
pub fn parse_head(text: &str) -> (String, Option<String>) {
    let t = text.trim();
    if let Some(r) = t.strip_prefix("ref:") {
        let refname = r.trim().to_string();
        let branch = refname
            .strip_prefix("refs/heads/")
            .unwrap_or(&refname)
            .to_string();
        (branch, Some(refname))
    } else if t.len() >= 40 && t[..40].chars().all(|c| c.is_ascii_hexdigit()) {
        ("(detached)".to_string(), Some(t[..40].to_string()))
    } else {
        (String::new(), None)
    }
}

fn is_sha40(s: &str) -> bool {
    s.len() >= 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// loose ref → packed-refs 순서로 해결.
pub fn resolve_ref(gitdir: &Path, refname: &str) -> Option<String> {
    let loose = gitdir.join(refname);
    if let Ok(s) = std::fs::read_to_string(&loose) {
        let s = s.trim().to_string();
        if is_sha40(&s) {
            return Some(s);
        }
    }
    let packed = std::fs::read_to_string(gitdir.join("packed-refs")).ok()?;
    parse_packed_refs(&packed)
        .into_iter()
        .find(|(name, _)| name == refname)
        .map(|(_, sha)| sha)
}

pub fn parse_packed_refs(text: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('^') {
            continue;
        }
        let mut it = line.splitn(2, ' ');
        let (Some(sha), Some(name)) = (it.next(), it.next()) else {
            continue;
        };
        let name = name.trim();
        if is_sha40(sha) && !name.is_empty() {
            v.push((name.to_string(), sha[..40].to_string()));
        }
    }
    v
}

/// .git/config에서 origin 원격 URL 추출.
pub fn parse_origin_url(config_text: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config_text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            let inner = l.trim_start_matches('[').trim_end_matches(']').trim();
            let mut parts = inner.splitn(2, char::is_whitespace);
            in_origin = parts.next() == Some("remote")
                && parts.next().map(|s| s.trim().trim_matches('"')) == Some("origin");
        } else if in_origin {
            if let Some((k, v)) = l.split_once('=') {
                if k.trim() == "url" {
                    let v = v.trim();
                    if !v.is_empty() {
                        return Some(v.to_string());
                    }
                }
            }
        }
    }
    None
}

/// 순수 판정: HEAD SHA vs 원격 브랜치 SHA.
fn state_from_refs(head_sha: Option<&str>, origin_sha: Option<&str>, url: Option<&str>) -> GitState {
    match (head_sha, origin_sha) {
        (Some(h), Some(o)) => {
            if h == o {
                GitState::Pushed
            } else {
                GitState::Ahead { ahead: 0 } // 개수는 tier2에서 확인
            }
        }
        (Some(_), None) => {
            if url.is_some() {
                GitState::Ahead { ahead: 0 } // 원격은 있지만 이 브랜치가 한 번도 푸시 안 됨
            } else {
                GitState::NoRemote
            }
        }
        _ => GitState::Unknown,
    }
}

fn inspect_repo_tier1(workdir: &Path) -> GitInfo {
    let Some(gitdir) = gitdir_of(workdir) else {
        return GitInfo::not_git();
    };
    let head_text = std::fs::read_to_string(gitdir.join("HEAD")).unwrap_or_default();
    let (branch, headref) = parse_head(&head_text);

    let head_sha: Option<String> = match &headref {
        Some(r) if is_sha40(r) => Some(r.clone()),
        Some(r) => resolve_ref(&gitdir, r),
        None => None,
    };

    let url = std::fs::read_to_string(gitdir.join("config"))
        .ok()
        .and_then(|c| parse_origin_url(&c));

    let origin_sha = if branch.is_empty() || branch == "(detached)" {
        None
    } else if url.is_some() || gitdir.join("refs/remotes/origin").exists() {
        resolve_ref(&gitdir, &format!("refs/remotes/origin/{branch}"))
    } else {
        None
    };

    let state = if branch.is_empty() {
        GitState::Unknown
    } else if head_sha.is_none() && headref.is_some() {
        // HEAD가 브랜치를 가리키지만 커밋이 하나도 없는 unborn 상태
        // → 모든 내용이 커밋/푸시되지 않은 것과 마찬가지
        GitState::Ahead { ahead: 0 }
    } else {
        state_from_refs(head_sha.as_deref(), origin_sha.as_deref(), url.as_deref())
    };

    GitInfo {
        state,
        dirty_files: None,
        branch,
        remote_url: url.unwrap_or_default(),
        repos: 1,
    }
}

// ---------------------------------------------------------------------------
// tier2: git CLI (타임아웃 적용)
// ---------------------------------------------------------------------------

fn git_available() -> bool {
    static GIT_OK: OnceLock<bool> = OnceLock::new();
    *GIT_OK.get_or_init(|| run_capture(git_cmd().arg("--version"), GIT_PROBE_TIMEOUT).is_some())
}

/// safe.directory=* 로 소유자 불일치 저장소(dubious ownership)도 검사할 수 있게 한다.
/// CREATE_NO_WINDOW로 GUI 실행 시 콘솔 창 깜빡임을 방지한다.
fn git_cmd() -> Command {
    let mut c = Command::new("git");
    c.arg("-c").arg("safe.directory=*");
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// stdout을 병렬 스레드로 즉시 드레인해 파이프 버퍼 교착을 방지하고,
/// 짧은 점진적 폴링(2ms→25ms)으로 프로세스 완료 대기 오버헤드를 최소화한다.
fn run_capture(cmd: &mut Command, timeout: Duration) -> Option<String> {
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut so) = stdout {
            let mut chunk = [0u8; 8192];
            loop {
                match so.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if buf.len() < MAX_CAPTURE_BYTES {
                            let take = (MAX_CAPTURE_BYTES - buf.len()).min(n);
                            buf.extend_from_slice(&chunk[..take]);
                        }
                    }
                }
            }
        }
        buf
    });

    let start = Instant::now();
    let mut sleep_ms = 2u64;
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                std::thread::sleep(Duration::from_millis(sleep_ms));
                sleep_ms = (sleep_ms * 2).min(25);
            }
            Err(_) => break false,
        }
    };

    let buf = reader.join().unwrap_or_default();
    if !success {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn refine_tier2(workdir: &Path, info: &mut GitInfo) {
    // 미푸시 개수 미확인 상태면 rev-list로 정밀 판정
    if matches!(info.state, GitState::Ahead { ahead: 0 }) && !info.branch.is_empty() {
        let spec = format!("HEAD...refs/remotes/origin/{}", info.branch);
        if let Some(out) = run_capture(
            git_cmd()
                .arg("--no-optional-locks")
                .arg("-C")
                .arg(workdir)
                .args(["rev-list", "--left-right", "--count"])
                .arg(&spec),
            REVLIST_TIMEOUT,
        ) {
            let mut it = out.split_whitespace();
            let ahead: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let behind: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            info.state = if ahead > 0 && behind > 0 {
                GitState::Diverged { ahead, behind }
            } else if ahead > 0 {
                GitState::Ahead { ahead }
            } else {
                GitState::Pushed // 참조는 다르지만 로컬 작업은 모두 푸시됨 (뒤처진 상태)
            };
        }
    }
    // 커밋 안 된 변경 파일 수
    if let Some(out) = run_capture(
        git_cmd()
            .arg("--no-optional-locks")
            .arg("-C")
            .arg(workdir)
            .args(["status", "--porcelain"]),
        STATUS_TIMEOUT,
    ) {
        info.dirty_files = Some(out.lines().filter(|l| !l.trim().is_empty()).count() as u32);
    }
}

// ---------------------------------------------------------------------------
// 집계
// ---------------------------------------------------------------------------

fn rank(s: &GitState) -> u8 {
    match s {
        GitState::Unknown => 0,
        GitState::Pushed => 1,
        GitState::NoRemote => 2,
        GitState::Ahead { .. } => 3,
        GitState::Diverged { .. } => 4,
        GitState::NotGit => 0,
    }
}

fn aggregate(infos: Vec<GitInfo>) -> GitInfo {
    debug_assert!(!infos.is_empty());
    let repos = infos.len() as u32;
    let mut worst = infos[0].clone();
    for i in &infos[1..] {
        if rank(&i.state) > rank(&worst.state) {
            worst.state = i.state.clone();
        }
        worst.dirty_files = match (worst.dirty_files, i.dirty_files) {
            (Some(a), Some(b)) => Some(a + b),
            (Some(a), None) => Some(a),
            (None, b) => b,
        };
        if worst.remote_url.is_empty() {
            worst.remote_url = i.remote_url.clone();
        }
    }
    worst.branch = if infos.iter().all(|i| i.branch == infos[0].branch) {
        infos[0].branch.clone()
    } else {
        format!("저장소 {repos}개")
    };
    worst.repos = repos;
    worst
}

// ---------------------------------------------------------------------------
// 테스트
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_head_forms() {
        let (b, r) = parse_head("ref: refs/heads/main\n");
        assert_eq!((b.as_str(), r.as_deref()), ("main", Some("refs/heads/main")));
        let (b, r) = parse_head("ref: refs/heads/feature/x\n");
        assert_eq!(b, "feature/x");
        let sha = "a".repeat(40);
        let (b, r) = parse_head(&sha);
        assert_eq!(b, "(detached)");
        assert_eq!(r.as_deref(), Some(sha.as_str()));
    }

    #[test]
    fn parse_packed_refs_lines() {
        let txt = "# pack-refs with: peeled fully-peeled sorted \nabc (skipped)\n0123456789abcdef0123456789abcdef01234567 refs/remotes/origin/main\n^peeled line skipped\n9876543210fedcba9876543210fedcba98765432 refs/heads/dev\n";
        let v = parse_packed_refs(txt);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], ("refs/remotes/origin/main".into(), "0123456789abcdef0123456789abcdef01234567".into()));
    }

    #[test]
    fn parse_origin_config() {
        let cfg = "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\turl = https://github.com/x/y.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[branch \"main\"]\n\tremote = origin\n";
        assert_eq!(parse_origin_url(cfg).as_deref(), Some("https://github.com/x/y.git"));
        let no_remote = "[core]\n\tbare = false\n";
        assert_eq!(parse_origin_url(no_remote), None);
    }

    #[test]
    fn state_from_refs_matrix() {
        let a = "1".repeat(40);
        let b = "2".repeat(40);
        let url = Some("https://x");
        assert_eq!(state_from_refs(Some(&a), Some(&a), url), GitState::Pushed);
        assert_eq!(
            state_from_refs(Some(&a), Some(&b), url),
            GitState::Ahead { ahead: 0 }
        );
        assert_eq!(
            state_from_refs(Some(&a), None, url),
            GitState::Ahead { ahead: 0 },
            "원격은 있으나 브랜치 미푸시"
        );
        assert_eq!(state_from_refs(Some(&a), None, None), GitState::NoRemote);
    }

    #[test]
    fn aggregate_picks_worst_state() {
        let mk = |s: GitState, d: Option<u32>| GitInfo {
            state: s,
            dirty_files: d,
            branch: "main".into(),
            remote_url: String::new(),
            repos: 1,
        };
        let agg = aggregate(vec![
            mk(GitState::Pushed, Some(2)),
            mk(GitState::Ahead { ahead: 3 }, None),
            mk(GitState::Pushed, Some(1)),
        ]);
        assert_eq!(agg.state, GitState::Ahead { ahead: 3 });
        assert_eq!(agg.dirty_files, Some(3));
        assert_eq!(agg.repos, 3);
        // 다른 브랜치면 "저장소 N개"
        let mut diff = mk(GitState::Pushed, None);
        diff.branch = "dev".into();
        let agg2 = aggregate(vec![mk(GitState::Pushed, None), diff]);
        assert_eq!(agg2.branch, "저장소 2개");
    }

    #[test]
    fn gitinfo_labels() {
        let mut g = GitInfo::not_git();
        assert_eq!(g.label(), "—");
        assert!(!g.is_risky());
        g.state = GitState::Pushed;
        g.dirty_files = Some(0);
        assert_eq!(g.label(), "✓ 푸시됨");
        g.state = GitState::Ahead { ahead: 3 };
        g.dirty_files = None;
        assert_eq!(g.label(), "↑3 미푸시");
        assert!(g.is_risky());
        g.dirty_files = Some(7);
        assert_eq!(g.label(), "↑3 미푸시 ●7");
        g.state = GitState::NoRemote;
        assert_eq!(g.label(), "원격 없음");
        assert!(g.is_risky());
    }

    #[test]
    fn real_repo_push_flow() {
        // git이 없는 환경에서는 건너뛴다
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("sj-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .output()
                .expect("git 실행 실패")
        };
        assert!(g(&["init", "-b", "main"]).status.success());
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        assert!(g(&["add", "."]).status.success());
        assert!(g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-m", "c1"]).status.success());

        // 원격 없음
        let info = inspect_repo_tier1(&dir);
        assert_eq!(info.state, GitState::NoRemote, "tier1: 원격 미설정");

        // 원격 URL 설정 + origin/main을 HEAD로 만들면 푸시된 것과 동일
        assert!(g(&["remote", "add", "origin", "https://github.com/x/y.git"]).status.success());
        let sha = String::from_utf8_lossy(&g(&["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_string();
        let origin_dir = dir.join(".git/refs/remotes/origin");
        std::fs::create_dir_all(&origin_dir).unwrap();
        std::fs::write(origin_dir.join("main"), format!("{sha}\n")).unwrap();
        let mut info = inspect_repo_tier1(&dir);
        assert_eq!(info.state, GitState::Pushed, "tier1: HEAD == origin/main");
        assert_eq!(info.remote_url, "https://github.com/x/y.git");

        // tier2: dirty 0
        refine_tier2(&dir, &mut info);
        assert_eq!(info.dirty_files, Some(0));

        // 새 커밋 → 1개 미푸시
        std::fs::write(dir.join("b.txt"), b"world").unwrap();
        assert!(g(&["add", "."]).status.success());
        assert!(g(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-m", "c2"]).status.success());
        let mut info = inspect_repo_tier1(&dir);
        assert_eq!(info.state, GitState::Ahead { ahead: 0 }, "tier1: 다름만 감지");
        refine_tier2(&dir, &mut info);
        assert_eq!(info.state, GitState::Ahead { ahead: 1 }, "tier2: 미푸시 1개");
        assert_eq!(info.dirty_files, Some(0));

        // 커밋 안 된 변경
        std::fs::write(dir.join("a.txt"), b"changed").unwrap();
        let mut info = inspect_repo_tier1(&dir);
        refine_tier2(&dir, &mut info);
        assert!(info.dirty_files.unwrap_or(0) >= 1, "커밋 안 된 변경 감지");
        assert!(info.is_risky());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unborn_branch_counts_as_unpushed() {
        let dir = std::env::temp_dir().join(format!("sj-unborn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // git init 직후: HEAD는 브랜치를 가리키지만 커밋이 없다
        let gd = dir.join(".git");
        std::fs::create_dir_all(gd.join("refs/heads")).unwrap();
        std::fs::write(gd.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(gd.join("config"), "[remote \"origin\"]\n\turl = https://github.com/x/y.git\n").unwrap();

        let info = inspect_repo_tier1(&dir);
        assert_eq!(info.state, GitState::Ahead { ahead: 0 }, "unborn → 미푸시 취급");
        assert_eq!(info.branch, "main");
        assert!(info.is_risky(), "커밋이 하나도 없으면 위험 상태");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_repos_by_depth() {
        let dir = std::env::temp_dir().join(format!("sj-repos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d2 = dir.join("project").join("inner");
        std::fs::create_dir_all(&d2).unwrap();
        std::fs::create_dir_all(d2.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("node_modules").join(".git2")).unwrap();
        let found = find_repos(&dir);
        assert_eq!(found.len(), 1, "2depth 저장소 1개 발견, node_modules는 제외");
        assert!(found[0].ends_with("inner"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
