//! 자가 설치/제거 — 외부 인스톨러 없이 단일 exe로 처리한다.
//!
//! 설치 (`--install`):
//!   1. exe를 %LOCALAPPDATA%\Programs\session-janitor 로 복사
//!   2. 시작 메뉴 바로가기 생성
//!   3. 프로그램 추가/제거(ARP) 레지스트리 등록 → 설정 앱에서 제거 가능
//! 제거 (`--uninstall`):
//!   1. ARP/자동실행/바로가기 제거
//!   2. 지연 삭제 명령으로 프로그램 폴더 삭제 (실행 중인 자기 자신도 삭제 가능)
//!   3. 실행 중인 모든 인스턴스 종료
//! ※ 사용자 세션 데이터(~/.claude, ~/.codex 등)와 설정 파일은 절대 삭제하지 않는다.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ARP_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\session-janitor";

/// 테스트용으로 키 이름을 바꿔 레지스트리 로직을 검증할 수 있게 분리.
#[cfg(test)]
fn arp_key(suffix: &str) -> String {
    format!("{arp}{suffix}", arp = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\session-janitor", suffix = suffix)
}

pub fn install_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("Programs").join("session-janitor"))
}

pub fn installed_exe() -> Option<PathBuf> {
    install_dir()
        .map(|d| d.join("session-janitor.exe"))
        .filter(|p| p.is_file())
}

pub fn is_installed() -> bool {
    installed_exe().is_some()
}

fn shortcut_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\session-janitor.lnk"))
}

// ---------------------------------------------------------------------------
// 레지스트리 (프로그램 추가/제거)
// ---------------------------------------------------------------------------

fn write_arp(key_name: &str, exe: &Path) -> Result<(), String> {
    let (hk, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(key_name, KEY_SET_VALUE | KEY_WRITE)
        .map_err(|e| format!("레지스트리 키 생성 실패: {e}"))?;
    let size_kb = (std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0) / 1024) as u32;
    let dir = exe.parent().unwrap_or(Path::new(".")).to_string_lossy().into_owned();
    let exe_s = exe.to_string_lossy().into_owned();
    hk.set_value("DisplayName", &"session-janitor")
        .map_err(|e| format!("DisplayName 실패: {e}"))?;
    hk.set_value("DisplayVersion", &crate::VERSION)
        .map_err(|e| format!("DisplayVersion 실패: {e}"))?;
    hk.set_value("Publisher", &"junseokandylee").ok();
    hk.set_value("DisplayIcon", &exe_s).ok();
    hk.set_value("InstallLocation", &dir).ok();
    hk.set_value("UninstallString", &format!("\"{}\" --uninstall", exe_s))
        .map_err(|e| format!("UninstallString 실패: {e}"))?;
    hk.set_value("NoModify", &1u32).ok();
    hk.set_value("NoRepair", &1u32).ok();
    hk.set_value("EstimatedSize", &size_kb).ok();
    Ok(())
}

fn remove_arp(key_name: &str) -> Result<(), String> {
    let hk = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_READ | KEY_WRITE,
        )
        .map_err(|e| format!("Uninstall 키 열기 실패: {e}"))?;
    match hk.delete_subkey_all(key_name.rsplit('\\').next().unwrap_or(key_name)) {
        Ok(()) => Ok(()),
        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("키 삭제 실패: {e}")),
    }
}

// ---------------------------------------------------------------------------
// 바로가기
// ---------------------------------------------------------------------------

fn create_shortcut(exe: &Path) -> Result<(), String> {
    let lnk = shortcut_path().ok_or("시작 메뉴 경로를 확인할 수 없습니다")?;
    let dir = exe.parent().unwrap_or(Path::new("."));
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Description = 'session-janitor'; $s.Save()",
        lnk.display(),
        exe.display(),
        dir.display()
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("PowerShell 실행 실패: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "바로가기 생성 실패: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 설치 / 제거
// ---------------------------------------------------------------------------

/// 현재 exe를 설치한다. (이미 설치 경로에서 실행 중이면 레지스트리/바로가기만 갱신)
pub fn install() -> Result<String, String> {
    let dir = install_dir().ok_or("설치 폴더 경로를 확인할 수 없습니다")?;
    let target = dir.join("session-janitor.exe");
    std::fs::create_dir_all(&dir).map_err(|e| format!("폴더 생성 실패: {e}"))?;

    let src = std::env::current_exe().map_err(|e| format!("현재 exe 확인 실패: {e}"))?;
    if src != target {
        std::fs::copy(&src, &target)
            .map_err(|e| format!("파일 복사 실패 (앱이 실행 중이면 종료 후 시도하세요): {e}"))?;
    }
    write_arp(ARP_KEY, &target)?;
    create_shortcut(&target)?;
    Ok(format!("설치 완료\n{}", target.display()))
}

/// 제거 수행. 프로세스를 종료하므로 반환하지 않는다.
pub fn perform_uninstall() -> ! {
    let _ = remove_arp(ARP_KEY);
    let _ = crate::autostart::set(false);
    if let Some(s) = shortcut_path() {
        let _ = std::fs::remove_file(s);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // 2초 후 자기 자신과 폴더 삭제 — 이 프로세스 종료 후에도 독립 실행됨.
            // cmd는 인자 따옴표 파싱이 깨지기 쉬워 PowerShell LiteralPath를 사용한다.
            let script = format!(
                "Start-Sleep -Seconds 2; Remove-Item -LiteralPath '{}' -Force -ErrorAction SilentlyContinue; Remove-Item -LiteralPath '{}' -Recurse -Force -ErrorAction SilentlyContinue",
                exe.display(),
                dir.display()
            );
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
    // 실행 중인 인스턴스(자기 자신 포함) 종료 — 아래 코드는 실행되지 않는다
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "session-janitor.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// 테스트
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arp_registry_roundtrip() {
        // 실제 HKCU에 테스트 전용 키를 만들었다가 지운다 (사용자 설치 키와 별개)
        let test_key = arp_key("Test");
        assert!(test_key.ends_with("session-janitorTest"));
        let exe = PathBuf::from(r"C:\dummy\session-janitor.exe");
        assert!(write_arp(&test_key, &exe).is_ok(), "ARP 키 쓰기");

        let hk = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall\session-janitorTest",
                KEY_READ,
            )
            .expect("테스트 ARP 키 존재");
        let name: String = hk.get_value("DisplayName").unwrap();
        assert_eq!(name, "session-janitor");
        let us: String = hk.get_value("UninstallString").unwrap();
        assert!(us.contains("--uninstall"));
        let ver: String = hk.get_value("DisplayVersion").unwrap();
        assert_eq!(ver, crate::VERSION);

        assert!(remove_arp(&test_key).is_ok(), "ARP 키 삭제");
        assert!(
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(
                    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\session-janitorTest",
                    KEY_READ,
                )
                .is_err(),
            "삭제 후 키 없음"
        );
    }

    #[test]
    fn install_paths_sane() {
        let d = install_dir().expect("LOCALAPPDATA 존재");
        assert!(d.to_string_lossy().contains("session-janitor"));
        // installed_exe는 파일이 있을 때만 Some
        let before = is_installed();
        assert_eq!(installed_exe().is_some(), before);
    }

    #[test]
    fn remove_arp_missing_key_is_ok() {
        assert!(remove_arp(&arp_key("DoesNotExist")).is_ok(), "없는 키 삭제는 성공으로 처리");
    }
}
