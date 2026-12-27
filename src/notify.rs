//! Windows 풍선 알림 (예약 스캔/자동 정리 결과).
//! PowerShell WinForms NotifyIcon을 한 번 띄우고 정리한다 — 외부 의존성 없음.

use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 풍선 알림 표시. 성공 여부만 반환 (실패해도 조용히 무시).
pub fn balloon(title: &str, body: &str) -> bool {
    let clean = |s: &str| s.replace('\'', "").replace('\n', " ");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
         $n = New-Object System.Windows.Forms.NotifyIcon; \
         $n.Icon = [System.Drawing.SystemIcons]::Information; \
         $n.Visible = $true; \
         $n.ShowBalloonTip(8000, '{t}', '{b}', 'Info'); \
         Start-Sleep -Seconds 6; $n.Dispose()",
        t = clean(title),
        b = clean(body),
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    matches!(out, Ok(o) if o.status.success())
}

/// 워커를 막지 않도록 별도 스레드에서 띄운다.
pub fn balloon_async(title: String, body: String) {
    std::thread::Builder::new()
        .name("balloon".into())
        .spawn(move || {
            balloon(&title, &body);
        })
        .ok();
}
