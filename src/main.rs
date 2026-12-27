#![windows_subsystem = "windows"]
//! session-janitor — AI 코딩 도구의 오래된 세션을 찾아 정리하는 Windows 트레이 앱.
//!
//! 실행 모드:
//!   (인자 없음)        GUI 실행 (트레이 + 창 표시; 파일명이 *-setup.exe면 원클릭 설치 마법사 실행)
//!   --background       창을 숨긴 채 트레이에서만 실행 (시작 프로그램용)
//!   --install [--yes]  설치 (%LOCALAPPDATA%\Programs\session-janitor)
//!   --uninstall [--yes] 제거
//!   --scan [--days N]  콘솔 모드: 청소 대상 검사 후 요약 출력 (JSON: --json)
//!   --version          버전 출력

mod autostart;
mod detect;
mod gitcheck;
mod icon;
mod installer;
mod model;
mod notify;
mod settings;
mod ui;
mod worker;

use model::Shared;
use settings::Settings;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use tray_icon::menu::{Menu, MenuItem};
use tray_icon::TrayIconBuilder;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    // 반드시 User32/TrayIcon/MessageBox 호출 전에 Per-Monitor V2 DPI 인식을 선언해야
    // HiDPI(125%~225%) 모니터에서 Windows 비트맵 확대(흐림) 없이 네이티브 해상도로 렌더된다.
    enable_per_monitor_dpi_v2();

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("session-janitor {VERSION}");
        return;
    }
    if args.iter().any(|a| a == "--scan") {
        cli_scan(&args);
        return;
    }
    // 설치/제거는 단일 인스턴스 락보다 먼저 처리 (GUI 실행 중에도 제거 가능해야 함)
    let is_setup_exe = args.len() == 1 && is_setup_binary_name();
    if is_setup_exe {
        let r = msg_box(
            &format!(
                "session-janitor v{VERSION}을(를) 이 PC에 설치할까요?\n\n\
                 • 설치 위치: %LOCALAPPDATA%\\Programs\\session-janitor\n\
                 • 시작 메뉴 바로가기 및 프로그램 추가/제거에 등록됩니다.\n\
                 • 관리자 권한이 필요하지 않습니다."
            ),
            "session-janitor 설치",
            MB_YESNO_INFO,
        );
        if r != 6 {
            return;
        }
        match installer::install() {
            Ok(msg) => {
                let launch = msg_box(
                    &format!("{msg}\n\n지금 session-janitor를 실행할까요?"),
                    "session-janitor 설치 완료",
                    MB_YESNO_INFO,
                );
                if launch == 6 {
                    if let Some(exe) = installer::installed_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                }
            }
            Err(e) => {
                msg_box(&e, "session-janitor 설치 실패", MB_OK_ERROR);
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--install") {
        let result = installer::install();
        if !args.iter().any(|a| a == "--yes") {
            match result {
                Ok(msg) => {
                    msg_box(
                        &format!("{msg}\n\n시작 메뉴에서 실행하거나 프로그램 추가/제거에서 관리할 수 있습니다."),
                        "session-janitor 설치",
                        MB_OK_INFO,
                    );
                }
                Err(e) => {
                    msg_box(&e, "설치 실패", MB_OK_ERROR);
                }
            }
        }
        return;
    }
    if args.iter().any(|a| a == "--uninstall") {
        let yes = args.iter().any(|a| a == "--yes");
        if !yes {
            let r = msg_box(
                "session-janitor를 이 PC에서 제거할까요?\n(설정 파일과 사용자 세션 데이터는 삭제되지 않습니다)",
                "session-janitor 제거",
                MB_YESNO_INFO,
            );
            if r != 6 { // IDYES
                return;
            }
        }
        installer::perform_uninstall(); // 반환하지 않음
    }

    // 단일 인스턴스 보장
    if !acquire_single_instance() {
        show_already_running();
        return;
    }

    let background = args.iter().any(|a| a == "--background");
    let initial_tab = args
        .iter()
        .position(|a| a == "--tab")
        .and_then(|i| args.get(i + 1))
        .map(|s| match s.to_ascii_lowercase().as_str() {
            "tools" => ui::Tab::Tools,
            "settings" => ui::Tab::Settings,
            _ => ui::Tab::Sessions,
        })
        .unwrap_or(ui::Tab::Sessions);
    let theme_override = args
        .iter()
        .position(|a| a == "--theme")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let cfg = Settings::load();
    let first_run = !cfg.first_run_done;

    let shared: Arc<Mutex<Shared>> = Arc::new(Mutex::new(Shared::default()));
    let settings = Arc::new(Mutex::new(cfg));
    {
        let mut s = settings.lock().unwrap();
        s.first_run_done = true;
        s.save();
    }

    let (cmd_tx, cmd_rx) = mpsc::channel::<worker::Cmd>();
    let (notify_tx, _notify_rx) = mpsc::channel::<worker::WorkerEvent>();
    let _worker = worker::spawn(shared.clone(), settings.clone(), cmd_rx, notify_tx);

    let start_visible = !background || first_run;

    // ---- 트레이 아이콘 ----
    let ic = icon::generate();
    let tray_icon = tray_icon::Icon::from_rgba(ic.rgba.clone(), ic.size as u32, ic.size as u32)
        .expect("트레이 아이콘 RGBA 생성 실패");

    let menu = Menu::new();
    let _ = menu.append(&MenuItem::with_id("open", "삭제 목록 열기", true, None));
    let _ = menu.append(&MenuItem::with_id("settings", "설정", true, None));
    let _ = menu.append(&tray_icon::menu::PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("scan", "지금 스캔", true, None));
    let _ = menu.append(&tray_icon::menu::PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("quit", "종료", true, None));

    let tray = TrayIconBuilder::new()
        .with_icon(tray_icon)
        .with_tooltip("session-janitor · 검사 준비 중…")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .expect("트레이 아이콘 생성 실패");
    let tray = Arc::new(Mutex::new(Some(tray)));

    // ---- 창 ----
    let icon_data = eframe::egui::IconData {
        width: ic.size as u32,
        height: ic.size as u32,
        rgba: ic.rgba,
    };
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 690.0])
            .with_min_inner_size([820.0, 540.0])
            .with_icon(Arc::new(icon_data))
            .with_visible(start_visible)
            .with_title("session-janitor"),
        ..Default::default()
    };

    let shared2 = shared.clone();
    let settings2 = settings.clone();
    let tray2 = tray.clone();
    let cmd2 = cmd_tx.clone();
    let app_creator: eframe::AppCreator = Box::new(move |cc: &eframe::CreationContext<'_>| {
        Ok(Box::new(ui::App::new(
            cc,
            shared2,
            settings2,
            cmd2,
            tray2,
            start_visible,
            initial_tab,
            theme_override,
        )) as Box<dyn eframe::App>)
    });

    let _ = eframe::run_native("session-janitor", opts, app_creator);

    // 창이 닫히면(종료 메뉴) 트레이를 제거하고 프로세스를 정리한다.
    tray.lock().unwrap().take();
    std::process::exit(0);
}

/// MessageBox 표시 후 선택값 반환 (IDYES=6).
const MB_OK_INFO: u32 = windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION
    | windows_sys::Win32::UI::WindowsAndMessaging::MB_SETFOREGROUND;
const MB_OK_ERROR: u32 = windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR
    | windows_sys::Win32::UI::WindowsAndMessaging::MB_SETFOREGROUND;
const MB_YESNO_INFO: u32 = MB_OK_INFO
    | windows_sys::Win32::UI::WindowsAndMessaging::MB_YESNO;

fn msg_box(text: &str, title: &str, flags: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let text_w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), text_w.as_ptr(), title_w.as_ptr(), flags) }
}

/// 프로세스 시작 최상단에서 Per-Monitor V2 DPI 인식을 활성화한다.
fn enable_per_monitor_dpi_v2() {
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    }
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE: isize = -3;
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE);
        }
    }
}

/// 실행 파일명이 `*-setup.exe` 형태인지 판별 (GitHub Release 원클릭 인스톨러 지원).
fn is_setup_binary_name() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()))
        .map(|stem| stem.ends_with("-setup") || stem.ends_with("_setup"))
        .unwrap_or(false)
}

/// 프로세스 수명 동안 유지되는 뮤텍스로 단일 인스턴스 보장.
fn acquire_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::w;
    unsafe {
        // HANDLE은 닫지 않는다 — 프로세스 수명 동안 뮤텍스가 유지된다.
        let _ = CreateMutexW(std::ptr::null(), 0, w!("session-janitor_SingleInstance_Mutex"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn show_already_running() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_SETFOREGROUND,
    };
    use windows_sys::w;
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            w!("session-janitor가 이미 실행 중입니다. (태스크바 트레이 아이콘 확인)"),
            w!("session-janitor"),
            MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

/// --scan 콘솔 모드: 감지 요약 + 청소 대상 목록 출력.
fn cli_scan(args: &[String]) {
    let mut cfg = Settings::load();
    if let Some(i) = args.iter().position(|a| a == "--days") {
        if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
            cfg.days = v.clamp(1, 365);
        }
    }
    let as_json = args.iter().any(|a| a == "--json");
    let t0 = std::time::Instant::now();
    let (entries, tools, errors) = detect::run_scan(&cfg);

    if as_json {
        let obj = serde_json::json!({
            "days": cfg.days,
            "scan_ms": t0.elapsed().as_millis(),
            "total_bytes": entries.iter().map(|e| e.size).sum::<u64>(),
            "tools": tools,
            "errors": errors,
            "entries": entries,
        });
        println!("{obj}");
        return;
    }

    println!("=== 감지된 도구 ===");
    for t in &tools {
        let mark = if t.detected { "✓" } else { " " };
        let detail = if t.detected {
            t.roots.first().cloned().unwrap_or_default()
        } else {
            "-".to_string()
        };
        println!("  [{mark}] {} ({}) {}", t.name, t.kind, detail);
    }
    println!();
    print!("{}", worker::summarize_scan(&entries));
    println!();
    println!("--- 상위 항목 (최대 25개) ---");
    for e in entries.iter().take(25) {
        let git_sfx = e
            .git
            .as_ref()
            .map(|g| format!("  {}", g.label()))
            .unwrap_or_default();
        println!(
            "  {:>9}  {:>4}일  [{}] {}{}",
            model::human(e.size),
            e.age_days,
            e.tool,
            e.label,
            git_sfx
        );
    }
    println!();
    println!("검사 시간: {}ms · 기준: {}일", t0.elapsed().as_millis(), cfg.days);
}
