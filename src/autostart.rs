//! Windows 시작 프로그램 등록 (HKCU\...\Run 키).

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "session-janitor";

fn exe_command() -> Option<String> {
    // 설치본이 있으면 그쪽 경로를 우선 사용 (개발 경로가 시작 프로그램에 남지 않게)
    let exe = crate::installer::installed_exe().or_else(|| std::env::current_exe().ok())?;
    Some(format!("\"{}\" --background", exe.display()))
}

/// 현재 자동 실행 등록 여부.
#[allow(dead_code)]
pub fn is_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(VALUE_NAME))
        .is_ok()
}

/// 자동 실행 켜기/끄기.
pub fn set(enabled: bool) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| format!("레지스트리 열기 실패: {e}"))?;
    if enabled {
        let cmd = exe_command().ok_or("실행 파일 경로를 확인할 수 없습니다")?;
        key.set_value(VALUE_NAME, &cmd).map_err(|e| format!("값 설정 실패: {e}"))
    } else {
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("값 삭제 실패: {e}")),
        }
    }
}
