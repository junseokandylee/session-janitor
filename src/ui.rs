//! Windows 11 네이티브(Fluent Design / WinUI 3) 스타일 egui UI.
//!
//! 특징:
//! - Windows 시스템 라이트/다크 테마 및 시스템 강조색(레지스트리) 자동 연동
//! - Segoe UI + 맑은 고딕 시스템 폰트 조합 + 깔끔한 벡터 라인 아이콘 (이모지 배제)
//! - Windows 11 좌측 NavigationView(좌측 강조선) + 탐색기형 클릭 정렬 ListView
//! - WinUI 3 토글 스위치(켬/끔), 설정 행 카드, ContentDialog 확인 창
//! - ViewCache 및 정리 기록 메모리 캐시로 유휴 프레임 비용 최소화

use crate::autostart;
use crate::model::{
    fmt_time, human, is_safe_recommended, Category, GitState, GitTone, HistoryRecord,
    SessionEntry, Shared,
};
use crate::settings::{CustomSource, Settings};
use crate::worker::Cmd;
use eframe::egui;
use egui::{
    Align, Color32, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke,
    TextWrapMode, Ui, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
use winreg::RegKey;

// ---------------------------------------------------------------------------
// Windows 11 Fluent 테마 & 시스템 레지스트리 연동
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
struct Palette {
    is_dark: bool,
    mica_bg: Color32,
    content_bg: Color32,
    surface: Color32,
    control_bg: Color32,
    control_hover: Color32,
    control_active: Color32,
    row_hover: Color32,
    row_selected: Color32,
    row_alt: Color32,
    border: Color32,
    border_strong: Color32,
    text: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_hover: Color32,
    accent_text: Color32,
    safe_fg: Color32,
    safe_bg: Color32,
    warn_fg: Color32,
    warn_bg: Color32,
    danger_fg: Color32,
    danger_bg: Color32,
    danger_btn: Color32,
    neutral_fg: Color32,
    neutral_bg: Color32,
}

fn read_windows_prefers_dark() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_READ,
        )
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(false)
}

fn read_windows_accent() -> Option<(u8, u8, u8)> {
    let abgr: u32 = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Microsoft\Windows\DWM", KEY_READ)
        .and_then(|k| k.get_value("AccentColor"))
        .ok()?;
    let r = (abgr & 0xFF) as u8;
    let g = ((abgr >> 8) & 0xFF) as u8;
    let b = ((abgr >> 16) & 0xFF) as u8;
    // 너무 어둡거나 무채색에 가까우면 기본 Windows 파란색 사용
    if r.max(g).max(b) < 40 {
        return None;
    }
    Some((r, g, b))
}

fn adjust_accent(rgb: (u8, u8, u8), is_dark: bool) -> (Color32, Color32, Color32) {
    let (r, g, b) = (rgb.0 as f32, rgb.1 as f32, rgb.2 as f32);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if is_dark {
        // 다크 모드에서는 가독성을 위해 밝게 보정
        let factor = if lum < 145.0 { 0.42 } else { 0.15 };
        let ar = (r + (255.0 - r) * factor).round() as u8;
        let ag = (g + (255.0 - g) * factor).round() as u8;
        let ab = (b + (255.0 - b) * factor).round() as u8;
        let base = Color32::from_rgb(ar, ag, ab);
        let hover = Color32::from_rgb(ar.saturating_sub(14), ag.saturating_sub(10), ab.saturating_sub(6));
        (base, hover, Color32::from_rgb(16, 16, 16))
    } else {
        // 라이트 모드에서는 흰 텍스트 대비가 충분하도록 약간 진하게 보정
        let scale = if lum > 155.0 { 0.75 } else { 0.92 };
        let ar = (r * scale).round() as u8;
        let ag = (g * scale).round() as u8;
        let ab = (b * scale).round() as u8;
        let base = Color32::from_rgb(ar, ag, ab);
        let hover = Color32::from_rgb(
            (ar as u16 + 14).min(255) as u8,
            (ag as u16 + 14).min(255) as u8,
            (ab as u16 + 14).min(255) as u8,
        );
        (base, hover, Color32::WHITE)
    }
}

fn build_palette(theme_mode: &str) -> Palette {
    let is_dark = match theme_mode {
        "dark" => true,
        "light" => false,
        _ => read_windows_prefers_dark(),
    };
    let sys_rgb = read_windows_accent().unwrap_or((0, 120, 212)); // Windows 기본 #0078D4
    let (accent, accent_hover, accent_text) = adjust_accent(sys_rgb, is_dark);

    if is_dark {
        Palette {
            is_dark: true,
            mica_bg: Color32::from_rgb(32, 32, 32),
            content_bg: Color32::from_rgb(36, 36, 36),
            surface: Color32::from_rgb(43, 43, 43),
            control_bg: Color32::from_rgb(51, 51, 51),
            control_hover: Color32::from_rgb(60, 60, 60),
            control_active: Color32::from_rgb(42, 42, 42),
            row_hover: Color32::from_rgb(52, 52, 52),
            row_selected: Color32::from_rgb(38, 59, 82),
            row_alt: Color32::from_rgb(40, 40, 40),
            border: Color32::from_rgb(58, 58, 58),
            border_strong: Color32::from_rgb(80, 80, 80),
            text: Color32::from_rgb(245, 245, 245),
            text_muted: Color32::from_rgb(184, 184, 184),
            accent,
            accent_hover,
            accent_text,
            safe_fg: Color32::from_rgb(108, 203, 95),
            safe_bg: Color32::from_rgb(36, 56, 38),
            warn_fg: Color32::from_rgb(252, 225, 0),
            warn_bg: Color32::from_rgb(63, 54, 26),
            danger_fg: Color32::from_rgb(255, 153, 164),
            danger_bg: Color32::from_rgb(68, 39, 38),
            danger_btn: Color32::from_rgb(196, 43, 28),
            neutral_fg: Color32::from_rgb(194, 194, 194),
            neutral_bg: Color32::from_rgb(55, 55, 55),
        }
    } else {
        Palette {
            is_dark: false,
            mica_bg: Color32::from_rgb(243, 243, 243),
            content_bg: Color32::from_rgb(249, 249, 249),
            surface: Color32::WHITE,
            control_bg: Color32::from_rgb(251, 251, 251),
            control_hover: Color32::from_rgb(242, 242, 242),
            control_active: Color32::from_rgb(234, 234, 234),
            row_hover: Color32::from_rgb(245, 245, 245),
            row_selected: Color32::from_rgb(229, 241, 251),
            row_alt: Color32::from_rgb(250, 250, 250),
            border: Color32::from_rgb(227, 227, 227),
            border_strong: Color32::from_rgb(198, 198, 198),
            text: Color32::from_rgb(20, 20, 20),
            text_muted: Color32::from_rgb(86, 86, 86),
            accent,
            accent_hover,
            accent_text,
            safe_fg: Color32::from_rgb(15, 123, 15),
            safe_bg: Color32::from_rgb(223, 246, 221),
            warn_fg: Color32::from_rgb(157, 93, 0),
            warn_bg: Color32::from_rgb(255, 244, 206),
            danger_fg: Color32::from_rgb(196, 43, 28),
            danger_bg: Color32::from_rgb(253, 231, 233),
            danger_btn: Color32::from_rgb(196, 43, 28),
            neutral_fg: Color32::from_rgb(93, 93, 93),
            neutral_bg: Color32::from_rgb(239, 239, 239),
        }
    }
}

fn apply_fluent_theme(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_fill = p.surface;
    visuals.panel_fill = p.mica_bg;
    visuals.faint_bg_color = p.row_alt;
    visuals.extreme_bg_color = p.surface;
    visuals.code_bg_color = p.control_bg;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.row_selected;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.rounding = Rounding::same(4.0);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = p.control_bg;
    visuals.widgets.inactive.weak_bg_fill = p.control_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.rounding = Rounding::same(4.0);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = p.control_hover;
    visuals.widgets.hovered.weak_bg_fill = p.control_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.rounding = Rounding::same(4.0);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.control_active;
    visuals.widgets.active.weak_bg_fill = p.control_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.rounding = Rounding::same(4.0);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = p.control_hover;
    visuals.widgets.open.weak_bg_fill = p.control_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.rounding = Rounding::same(4.0);
    visuals.widgets.open.expansion = 0.0;

    visuals.window_rounding = Rounding::same(8.0);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 4.0),
        blur: 14.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if p.is_dark { 90 } else { 30 }),
    };
    visuals.window_shadow = visuals.popup_shadow;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    // Windows 11 얇은 플로팅 스크롤바
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 6.0;
    scroll.floating_width = 3.0;
    scroll.handle_min_length = 28.0;
    scroll.bar_outer_margin = 2.0;
    style.spacing.scroll = scroll;
    ctx.set_style(style);
    ctx.tessellation_options_mut(|opts| {
        opts.round_text_to_pixels = true;
    });
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}

fn paint_sharp_text(
    painter: &egui::Painter,
    pos: Pos2,
    anchor: egui::Align2,
    text: impl ToString,
    font_id: FontId,
    color: Color32,
) {
    let snapped = painter.round_pos_to_pixels(pos);
    painter.text(snapped, anchor, text, font_id, color);
}

fn paint_sharp_galley(
    painter: &egui::Painter,
    pos: Pos2,
    galley: Arc<egui::Galley>,
    color: Color32,
) {
    let snapped = painter.round_pos_to_pixels(pos);
    painter.galley(snapped, galley, color);
}

// ---------------------------------------------------------------------------
// 깔끔한 Fluent 벡터 라인 아이콘 (이모지 대신 고해상도 선 아이콘)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum FluentIcon {
    List,
    Tools,
    Settings,
    Refresh,
    Folder,
    Pin,
    Warning,
    Check,
    Search,
    Close,
    ChevronDown,
    ChevronRight,
    Minus,
    Plus,
}

fn paint_icon(painter: &egui::Painter, rect: Rect, icon: FluentIcon, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let r = s * 0.42;
    let stroke = Stroke::new(1.35_f32, color);

    match icon {
        FluentIcon::List => {
            for dy in [-r * 0.65, 0.0, r * 0.65] {
                let y = c.y + dy;
                painter.circle_filled(Pos2::new(c.x - r * 0.72, y), 1.2, color);
                painter.line_segment(
                    [Pos2::new(c.x - r * 0.3, y), Pos2::new(c.x + r * 0.85, y)],
                    stroke,
                );
            }
        }
        FluentIcon::Tools => {
            let gap = 1.5;
            let cell = r - gap * 0.5;
            for &(dx, dy) in &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let min_x = if dx < 0.0 { c.x - r } else { c.x + gap * 0.5 };
                let min_y = if dy < 0.0 { c.y - r } else { c.y + gap * 0.5 };
                let sq = Rect::from_min_size(Pos2::new(min_x, min_y), Vec2::splat(cell));
                painter.rect_stroke(sq, Rounding::same(1.5), stroke);
            }
        }
        FluentIcon::Settings => {
            painter.circle_stroke(c, r * 0.52, stroke);
            painter.circle_filled(c, r * 0.18, color);
            for k in 0..6 {
                let a = (k as f32) * std::f32::consts::TAU / 6.0;
                let p0 = Pos2::new(c.x + a.cos() * r * 0.62, c.y + a.sin() * r * 0.62);
                let p1 = Pos2::new(c.x + a.cos() * r * 0.95, c.y + a.sin() * r * 0.95);
                painter.line_segment([p0, p1], stroke);
            }
        }
        FluentIcon::Refresh => {
            let steps = 14;
            let start = -0.35_f32;
            let end = std::f32::consts::TAU - 1.05;
            let pts: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let t = start + (end - start) * (i as f32 / steps as f32);
                    Pos2::new(c.x + t.cos() * r * 0.78, c.y + t.sin() * r * 0.78)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            let tip = Pos2::new(c.x + start.cos() * r * 0.78, c.y + start.sin() * r * 0.78);
            painter.line_segment([tip, Pos2::new(tip.x - 3.5, tip.y - 0.8)], stroke);
            painter.line_segment([tip, Pos2::new(tip.x - 0.5, tip.y - 3.8)], stroke);
        }
        FluentIcon::Folder => {
            let left = c.x - r * 0.9;
            let right = c.x + r * 0.9;
            let top = c.y - r * 0.65;
            let bot = c.y + r * 0.72;
            let mid_x = c.x - r * 0.1;
            let tab_y = c.y - r * 0.35;
            let pts = vec![
                Pos2::new(left, bot),
                Pos2::new(left, top),
                Pos2::new(mid_x - 1.5, top),
                Pos2::new(mid_x + 1.0, tab_y),
                Pos2::new(right, tab_y),
                Pos2::new(right, bot),
                Pos2::new(left, bot),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        FluentIcon::Pin => {
            // 깔끔한 세로 핀 형태
            painter.line_segment(
                [Pos2::new(c.x - r * 0.5, c.y - r * 0.7), Pos2::new(c.x + r * 0.5, c.y - r * 0.7)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.35, c.y - r * 0.7), Pos2::new(c.x - r * 0.5, c.y + r * 0.1)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + r * 0.35, c.y - r * 0.7), Pos2::new(c.x + r * 0.5, c.y + r * 0.1)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.65, c.y + r * 0.1), Pos2::new(c.x + r * 0.65, c.y + r * 0.1)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y + r * 0.1), Pos2::new(c.x, c.y + r * 0.85)],
                stroke,
            );
        }
        FluentIcon::Warning => {
            let pts = vec![
                Pos2::new(c.x, c.y - r * 0.85),
                Pos2::new(c.x + r * 0.9, c.y + r * 0.75),
                Pos2::new(c.x - r * 0.9, c.y + r * 0.75),
                Pos2::new(c.x, c.y - r * 0.85),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.25), Pos2::new(c.x, c.y + r * 0.25)],
                stroke,
            );
            painter.circle_filled(Pos2::new(c.x, c.y + r * 0.52), 1.0, color);
        }
        FluentIcon::Check => {
            let pts = vec![
                Pos2::new(c.x - r * 0.7, c.y + r * 0.05),
                Pos2::new(c.x - r * 0.15, c.y + r * 0.6),
                Pos2::new(c.x + r * 0.8, c.y - r * 0.55),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(1.6_f32, color)));
        }
        FluentIcon::Search => {
            let cc = Pos2::new(c.x - r * 0.15, c.y - r * 0.15);
            painter.circle_stroke(cc, r * 0.55, stroke);
            painter.line_segment(
                [
                    Pos2::new(cc.x + r * 0.4, cc.y + r * 0.4),
                    Pos2::new(c.x + r * 0.85, c.y + r * 0.85),
                ],
                stroke,
            );
        }
        FluentIcon::Close => {
            let d = r * 0.62;
            painter.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], stroke);
            painter.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], stroke);
        }
        FluentIcon::ChevronDown => {
            let pts = vec![
                Pos2::new(c.x - r * 0.65, c.y - r * 0.28),
                Pos2::new(c.x, c.y + r * 0.38),
                Pos2::new(c.x + r * 0.65, c.y - r * 0.28),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        FluentIcon::ChevronRight => {
            let pts = vec![
                Pos2::new(c.x - r * 0.28, c.y - r * 0.65),
                Pos2::new(c.x + r * 0.38, c.y),
                Pos2::new(c.x - r * 0.28, c.y + r * 0.65),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        FluentIcon::Minus => {
            painter.line_segment(
                [Pos2::new(c.x - r * 0.62, c.y), Pos2::new(c.x + r * 0.62, c.y)],
                stroke,
            );
        }
        FluentIcon::Plus => {
            painter.line_segment(
                [Pos2::new(c.x - r * 0.62, c.y), Pos2::new(c.x + r * 0.62, c.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.62), Pos2::new(c.x, c.y + r * 0.62)],
                stroke,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// WinUI 3 재사용 컨트롤
// ---------------------------------------------------------------------------

/// Windows 11 NavigationView 좌측 메뉴 항목 (선택 시 좌측 3px 강조 바).
fn fluent_nav_item(
    ui: &mut Ui,
    p: &Palette,
    icon: FluentIcon,
    label: &str,
    badge: Option<&str>,
    selected: bool,
) -> egui::Response {
    let desired = Vec2::new(ui.available_width(), 36.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let fill = if selected {
        if p.is_dark {
            Color32::from_rgb(45, 45, 45)
        } else {
            Color32::from_rgb(234, 234, 234)
        }
    } else if resp.hovered() {
        p.control_hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, Rounding::same(4.0), fill);
    }

    // Windows 11 시그니처 좌측 강조 인디케이터 바
    if selected {
        let pill = Rect::from_min_size(
            Pos2::new(rect.min.x + 2.0, rect.center().y - 8.0),
            Vec2::new(3.0, 16.0),
        );
        ui.painter().rect_filled(pill, Rounding::same(1.5), p.accent);
    }

    let icon_col = if selected { p.accent } else { p.text_muted };
    let icon_rect = Rect::from_center_size(Pos2::new(rect.min.x + 22.0, rect.center().y), Vec2::splat(15.0));
    paint_icon(ui.painter(), icon_rect, icon, icon_col);

    paint_sharp_text(
        ui.painter(),
        Pos2::new(rect.min.x + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if selected { bold_font(13.5) } else { FontId::proportional(13.5) },
        p.text,
    );

    if let Some(b) = badge {
        paint_sharp_text(
            ui.painter(),
            Pos2::new(rect.max.x - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            b,
            FontId::proportional(12.0),
            if selected { p.text } else { p.text_muted },
        );
    }

    resp
}

/// WinUI 3 토글 스위치 (40x20 pill + 켬/끔 텍스트).
fn fluent_toggle(ui: &mut Ui, p: &Palette, on: &mut bool, show_text: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if show_text {
            ui.label(
                RichText::new(if *on { "켬" } else { "끔" })
                    .size(12.5)
                    .color(if *on { p.text } else { p.text_muted }),
            );
        }
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 20.0), Sense::click());
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }
        let bg = if *on {
            if resp.hovered() { p.accent_hover } else { p.accent }
        } else if resp.hovered() {
            p.control_hover
        } else {
            p.control_bg
        };
        ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
        if !*on {
            ui.painter()
                .rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.0_f32, p.border_strong));
        }
        let thumb_x = if *on { rect.max.x - 10.0 } else { rect.min.x + 10.0 };
        let thumb_r = if resp.hovered() { 6.3 } else { 5.6 };
        let thumb_col = if *on { p.accent_text } else { p.text_muted };
        ui.painter()
            .circle_filled(Pos2::new(thumb_x, rect.center().y), thumb_r, thumb_col);
    });
    changed
}

/// WinUI 3 Pivot 필터 탭 (활성 시 하단 2px 강조선).
fn fluent_pivot(ui: &mut Ui, p: &Palette, label: &str, active: bool) -> egui::Response {
    let text_col = if active { p.text } else { p.text_muted };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(13.0), text_col);
    let desired = Vec2::new(galley.size().x + 16.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.hovered() && !active {
        ui.painter().rect_filled(rect, Rounding::same(4.0), p.control_hover);
    }
    paint_sharp_galley(
        ui.painter(),
        Pos2::new(rect.min.x + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_col,
    );
    if active {
        let bar = Rect::from_min_max(
            Pos2::new(rect.min.x + 8.0, rect.max.y - 2.5),
            Pos2::new(rect.max.x - 8.0, rect.max.y),
        );
        ui.painter().rect_filled(bar, Rounding::same(1.2), p.accent);
    }
    resp
}

/// WinUI 3 설정 행 카드 (좌측 제목+설명, 우측 컨트롤).
fn setting_card_row(
    ui: &mut Ui,
    p: &Palette,
    title: &str,
    desc: &str,
    right_ctrl: impl FnOnce(&mut Ui),
) {
    Frame::none()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(Rounding::same(5.0))
        .inner_margin(Margin::symmetric(16.0, 11.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(13.5).color(p.text));
                    if !desc.is_empty() {
                        ui.label(RichText::new(desc).size(11.5).color(p.text_muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    right_ctrl(ui);
                });
            });
        });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FluentBtn {
    Standard,
    Accent,
    Danger,
    Subtle,
}

/// WinUI 3 규격 버튼: 4px 라운딩, 호버 확장 없음, 입체감 있는 하단(라이트)/상단(다크) 1px 베벨.
#[allow(clippy::too_many_arguments)]
fn fluent_btn_ex(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    kind: FluentBtn,
    height: f32,
    min_width: f32,
    enabled: bool,
    icon: Option<FluentIcon>,
) -> egui::Response {
    let font_size = if height <= 25.0 { 12.0 } else { 13.0 };
    let pad_x = if kind == FluentBtn::Subtle { 8.0 } else { 13.0 };
    let icon_gap = if icon.is_some() { 18.0 } else { 0.0 };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(font_size), p.text);
    let w = (galley.size().x + pad_x * 2.0 + icon_gap).max(min_width);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), sense);

    let pressed = enabled && resp.is_pointer_button_down_on();
    let hovered = enabled && resp.hovered();

    let (fill, fg, border_col, bevel_col) = if !enabled {
        (
            if kind == FluentBtn::Subtle { Color32::TRANSPARENT } else { p.control_bg },
            p.text_muted.gamma_multiply(0.7),
            if kind == FluentBtn::Subtle { Color32::TRANSPARENT } else { p.border },
            None,
        )
    } else {
        match kind {
            FluentBtn::Standard => {
                let bg = if pressed {
                    p.control_active
                } else if hovered {
                    p.control_hover
                } else if p.is_dark {
                    Color32::from_rgb(54, 54, 54)
                } else {
                    Color32::from_rgb(254, 254, 254)
                };
                let fg = if pressed { p.text_muted } else { p.text };
                let border = if p.is_dark { Color32::from_rgb(66, 66, 66) } else { Color32::from_rgb(225, 225, 225) };
                let bevel = if pressed {
                    None
                } else if p.is_dark {
                    Some((true, Color32::from_rgb(80, 80, 80))) // 다크: 상단 미세 하이라이트
                } else {
                    Some((false, Color32::from_rgb(200, 200, 200))) // 라이트: 하단 1px 베벨
                };
                (bg, fg, border, bevel)
            }
            FluentBtn::Accent => {
                let bg = if pressed {
                    p.accent.gamma_multiply(0.86)
                } else if hovered {
                    p.accent_hover
                } else {
                    p.accent
                };
                let fg = if pressed { p.accent_text.gamma_multiply(0.85) } else { p.accent_text };
                let bevel = if pressed {
                    None
                } else {
                    Some((false, Color32::from_black_alpha(if p.is_dark { 60 } else { 72 })))
                };
                (bg, fg, bg, bevel)
            }
            FluentBtn::Danger => {
                let bg = if pressed {
                    Color32::from_rgb(166, 34, 22)
                } else if hovered {
                    Color32::from_rgb(209, 52, 38)
                } else {
                    p.danger_btn
                };
                let bevel = if pressed {
                    None
                } else {
                    Some((false, Color32::from_black_alpha(80)))
                };
                (bg, Color32::WHITE, bg, bevel)
            }
            FluentBtn::Subtle => {
                let bg = if pressed {
                    p.control_active
                } else if hovered {
                    p.control_hover
                } else {
                    Color32::TRANSPARENT
                };
                let fg = if hovered || pressed { p.text } else { p.accent };
                (bg, fg, Color32::TRANSPARENT, None)
            }
        }
    };

    let rounding = Rounding::same(4.0);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, rounding, fill);
    }
    if border_col != Color32::TRANSPARENT {
        ui.painter().rect_stroke(rect, rounding, Stroke::new(1.0_f32, border_col));
    }
    if let Some((is_top, bcol)) = bevel_col {
        let y = if is_top { rect.min.y + 0.5 } else { rect.max.y - 0.5 };
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 3.0, y), Pos2::new(rect.max.x - 3.0, y)],
            Stroke::new(1.0_f32, bcol),
        );
    }

    // 아이콘 + 텍스트 중앙 배치
    let text_galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(font_size), fg);
    let content_w = text_galley.size().x + if icon.is_some() { 19.0 } else { 0.0 };
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(Pos2::new(x + 6.5, rect.center().y), Vec2::splat(13.0));
        paint_icon(ui.painter(), ic_rect, ic, fg);
        x += 19.0;
    }
    paint_sharp_galley(
        ui.painter(),
        Pos2::new(x, rect.center().y - text_galley.size().y * 0.5),
        text_galley,
        fg,
    );

    resp
}

fn fluent_btn(ui: &mut Ui, p: &Palette, label: &str) -> egui::Response {
    fluent_btn_ex(ui, p, label, FluentBtn::Standard, 30.0, 0.0, true, None)
}

fn fluent_btn_compact(ui: &mut Ui, p: &Palette, label: &str) -> egui::Response {
    fluent_btn_ex(ui, p, label, FluentBtn::Standard, 26.0, 0.0, true, None)
}

fn fluent_subtle_btn(ui: &mut Ui, p: &Palette, label: &str) -> egui::Response {
    fluent_btn_ex(ui, p, label, FluentBtn::Subtle, 24.0, 0.0, true, None)
}

fn fluent_accent_button(ui: &mut Ui, p: &Palette, label: &str, enabled: bool) -> egui::Response {
    fluent_btn_ex(ui, p, label, FluentBtn::Accent, 30.0, 0.0, enabled, None)
}

fn fluent_danger_button(ui: &mut Ui, p: &Palette, label: &str, enabled: bool) -> egui::Response {
    fluent_btn_ex(ui, p, label, FluentBtn::Danger, 30.0, 0.0, enabled, None)
}

fn fluent_icon_btn(ui: &mut Ui, p: &Palette, icon: FluentIcon, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, Rounding::same(4.0), p.control_active);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(4.0), p.control_hover);
    }
    let ic = Rect::from_center_size(rect.center(), Vec2::splat(13.5));
    paint_icon(ui.painter(), ic, icon, if resp.hovered() { p.text } else { p.text_muted });
    resp.on_hover_text(tip)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckState {
    Unchecked,
    Checked,
    Indeterminate,
}

/// WinUI 3 18x18 체크박스 (3상태 Indeterminate 지원).
fn fluent_checkbox_tristate(ui: &mut Ui, p: &Palette, state: CheckState, label: Option<&str>) -> egui::Response {
    let box_sz = 18.0;
    let label_galley = label.map(|l| {
        ui.painter()
            .layout_no_wrap(l.to_string(), FontId::proportional(13.0), p.text)
    });
    let total_w = box_sz + label_galley.as_ref().map(|g| 8.0 + g.size().x).unwrap_or(0.0);
    let total_h = 22.0;
    let (full_rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());

    let box_rect = Rect::from_min_size(
        Pos2::new(full_rect.min.x, full_rect.center().y - box_sz * 0.5),
        Vec2::splat(box_sz),
    );
    let rounding = Rounding::same(3.5);
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    match state {
        CheckState::Unchecked => {
            let fill = if pressed {
                p.control_active
            } else if hovered {
                p.control_hover
            } else if p.is_dark {
                Color32::from_rgb(38, 38, 38)
            } else {
                Color32::WHITE
            };
            let border = if hovered || pressed {
                p.text_muted
            } else if p.is_dark {
                Color32::from_rgb(154, 154, 154)
            } else {
                Color32::from_rgb(134, 134, 134)
            };
            ui.painter().rect_filled(box_rect, rounding, fill);
            ui.painter().rect_stroke(box_rect, rounding, Stroke::new(1.15_f32, border));
        }
        CheckState::Checked | CheckState::Indeterminate => {
            let fill = if pressed {
                p.accent.gamma_multiply(0.85)
            } else if hovered {
                p.accent_hover
            } else {
                p.accent
            };
            ui.painter().rect_filled(box_rect, rounding, fill);
            let c = box_rect.center();
            if state == CheckState::Checked {
                let pts = vec![
                    Pos2::new(c.x - 4.4, c.y + 0.2),
                    Pos2::new(c.x - 1.2, c.y + 3.4),
                    Pos2::new(c.x + 4.8, c.y - 3.2),
                ];
                ui.painter().add(egui::Shape::line(pts, Stroke::new(1.75_f32, p.accent_text)));
            } else {
                ui.painter().line_segment(
                    [Pos2::new(c.x - 4.2, c.y), Pos2::new(c.x + 4.2, c.y)],
                    Stroke::new(1.85_f32, p.accent_text),
                );
            }
        }
    }

    if let Some(g) = label_galley {
        paint_sharp_galley(
            ui.painter(),
            Pos2::new(box_rect.max.x + 8.0, full_rect.center().y - g.size().y * 0.5),
            g,
            p.text,
        );
    }

    resp
}

fn fluent_checkbox(ui: &mut Ui, p: &Palette, checked: &mut bool, label: Option<&str>) -> bool {
    let state = if *checked { CheckState::Checked } else { CheckState::Unchecked };
    if fluent_checkbox_tristate(ui, p, state, label).clicked() {
        *checked = !*checked;
        true
    } else {
        false
    }
}

/// WinUI 3 TextBox (포커스 시 하단 2px 강조선, 4면 네온 아웃라인 제거).
fn fluent_text_box(ui: &mut Ui, p: &Palette, text: &mut String, hint: &str, width: f32) -> bool {
    let h = 30.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let inner = rect.shrink2(Vec2::new(9.0, 5.0));

    // 배경을 먼저 그린 뒤 TextEdit(frame=false)을 배치해 포커스 여부를 확인한다
    let bg = if p.is_dark { Color32::from_rgb(45, 45, 45) } else { Color32::WHITE };
    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);

    let resp = ui.put(
        inner,
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(p.text_muted))
            .frame(false)
            .font(FontId::proportional(13.0)),
    );

    let focused = resp.has_focus();
    ui.painter()
        .rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, p.border));
    if focused {
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 2.0, rect.max.y - 1.0), Pos2::new(rect.max.x - 2.0, rect.max.y - 1.0)],
            Stroke::new(2.0_f32, p.accent),
        );
    } else {
        let bot = if p.is_dark { Color32::from_rgb(138, 138, 138) } else { Color32::from_rgb(134, 134, 134) };
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 3.0, rect.max.y - 0.5), Pos2::new(rect.max.x - 3.0, rect.max.y - 0.5)],
            Stroke::new(1.0_f32, bot),
        );
    }
    resp.changed()
}

/// WinUI 3 AutoSuggestBox 스타일 검색창 (우측 내부 돋보기 / 지우기 × 버튼 내장).
fn fluent_search_box(ui: &mut Ui, p: &Palette, text: &mut String, hint: &str, width: f32) -> bool {
    let h = 30.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let bg = if p.is_dark { Color32::from_rgb(45, 45, 45) } else { Color32::WHITE };
    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);

    let edit_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 9.0, rect.min.y + 5.0),
        Pos2::new(rect.max.x - 28.0, rect.max.y - 5.0),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(p.text_muted))
            .frame(false)
            .font(FontId::proportional(13.0)),
    );

    let mut changed = resp.changed();
    let icon_btn_rect = Rect::from_center_size(Pos2::new(rect.max.x - 14.0, rect.center().y), Vec2::splat(22.0));
    if !text.is_empty() {
        let clear_resp = ui.interact(icon_btn_rect, resp.id.with("clear"), Sense::click());
        if clear_resp.hovered() {
            ui.painter().rect_filled(icon_btn_rect, Rounding::same(3.0), p.control_hover);
        }
        paint_icon(
            ui.painter(),
            Rect::from_center_size(icon_btn_rect.center(), Vec2::splat(11.0)),
            FluentIcon::Close,
            if clear_resp.hovered() { p.text } else { p.text_muted },
        );
        if clear_resp.clicked() {
            text.clear();
            changed = true;
        }
    } else {
        paint_icon(
            ui.painter(),
            Rect::from_center_size(icon_btn_rect.center(), Vec2::splat(13.0)),
            FluentIcon::Search,
            p.text_muted,
        );
    }

    let focused = resp.has_focus();
    ui.painter()
        .rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, p.border));
    if focused {
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 2.0, rect.max.y - 1.0), Pos2::new(rect.max.x - 2.0, rect.max.y - 1.0)],
            Stroke::new(2.0_f32, p.accent),
        );
    } else {
        let bot = if p.is_dark { Color32::from_rgb(138, 138, 138) } else { Color32::from_rgb(134, 134, 134) };
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 3.0, rect.max.y - 0.5), Pos2::new(rect.max.x - 3.0, rect.max.y - 0.5)],
            Stroke::new(1.0_f32, bot),
        );
    }
    changed
}

/// WinUI 3 ComboBox (벡터 셰브론 + 둥근 Flyout 팝업 + 선택 항목 좌측 강조선).
fn fluent_dropdown(
    ui: &mut Ui,
    id_salt: &str,
    p: &Palette,
    width: f32,
    current_value: &mut String,
    options: &[(String, String)],
) -> bool {
    let h = 30.0;
    let popup_id = ui.make_persistent_id(id_salt);
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let bg = if pressed {
        p.control_active
    } else if hovered || is_open {
        p.control_hover
    } else if p.is_dark {
        Color32::from_rgb(54, 54, 54)
    } else {
        Color32::from_rgb(254, 254, 254)
    };
    let border = if p.is_dark { Color32::from_rgb(66, 66, 66) } else { Color32::from_rgb(225, 225, 225) };
    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
    ui.painter().rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));
    if !pressed {
        let bevel = if p.is_dark { Color32::from_rgb(80, 80, 80) } else { Color32::from_rgb(200, 200, 200) };
        let y = if p.is_dark { rect.min.y + 0.5 } else { rect.max.y - 0.5 };
        ui.painter().line_segment(
            [Pos2::new(rect.min.x + 3.0, y), Pos2::new(rect.max.x - 3.0, y)],
            Stroke::new(1.0_f32, bevel),
        );
    }

    let selected_label = options
        .iter()
        .find(|(v, _)| v == current_value)
        .map(|(_, l)| l.as_str())
        .unwrap_or(current_value.as_str());

    let text_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 10.0, rect.min.y),
        Pos2::new(rect.max.x - 26.0, rect.max.y),
    );
    let clipped = ui.painter().with_clip_rect(text_rect);
    paint_sharp_text(
        &clipped,
        Pos2::new(text_rect.min.x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        selected_label,
        FontId::proportional(13.0),
        p.text,
    );
    let chev_rect = Rect::from_center_size(Pos2::new(rect.max.x - 14.0, rect.center().y), Vec2::splat(11.0));
    paint_icon(ui.painter(), chev_rect, FluentIcon::ChevronDown, p.text_muted);

    let mut changed = false;
    if is_open {
        let ctx = ui.ctx().clone();
        let area_resp = egui::Area::new(popup_id.with("flyout"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(rect.min.x, rect.max.y + 4.0))
            .show(&ctx, |ui| {
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::same(4.0))
                    .shadow(ctx.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        let pop_w = width.max(150.0) - 8.0;
                        ui.set_min_width(pop_w);
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for (val, lbl) in options {
                                let is_sel = val == current_value;
                                let (or, oresp) = ui.allocate_exact_size(Vec2::new(pop_w, 30.0), Sense::click());
                                if is_sel {
                                    ui.painter().rect_filled(or, Rounding::same(4.0), p.control_hover);
                                    let pill = Rect::from_min_size(
                                        Pos2::new(or.min.x + 2.0, or.center().y - 7.0),
                                        Vec2::new(3.0, 14.0),
                                    );
                                    ui.painter().rect_filled(pill, Rounding::same(1.5), p.accent);
                                } else if oresp.hovered() {
                                    ui.painter().rect_filled(or, Rounding::same(4.0), p.control_hover);
                                }
                                paint_sharp_text(
                                    ui.painter(),
                                    Pos2::new(or.min.x + 12.0, or.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    lbl,
                                    if is_sel { bold_font(13.0) } else { FontId::proportional(13.0) },
                                    p.text,
                                );
                                if oresp.clicked() {
                                    if current_value != val {
                                        *current_value = val.clone();
                                        changed = true;
                                    }
                                    ui.memory_mut(|m| m.close_popup());
                                }
                            }
                        });
                    });
            });

        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside_click = ctx.input(|i| i.pointer.any_click())
            && !resp.hovered()
            && !area_resp.response.hovered();
        if esc || outside_click {
            ui.memory_mut(|m| m.close_popup());
        }
    }

    changed
}

/// WinUI 3 NumberBox (Inline +/- 스핀 버튼 + 마우스 휠 지원).
fn fluent_number_box(
    ui: &mut Ui,
    p: &Palette,
    value: &mut u32,
    min: u32,
    max: u32,
    suffix: &str,
    width: f32,
) -> bool {
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let bg = if p.is_dark { Color32::from_rgb(45, 45, 45) } else { Color32::WHITE };
    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
    ui.painter().rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, p.border));
    let bot = if p.is_dark { Color32::from_rgb(138, 138, 138) } else { Color32::from_rgb(134, 134, 134) };
    ui.painter().line_segment(
        [Pos2::new(rect.min.x + 3.0, rect.max.y - 0.5), Pos2::new(rect.max.x - 3.0, rect.max.y - 0.5)],
        Stroke::new(1.0_f32, bot),
    );

    let mut changed = false;

    // 마우스 휠 증감
    if resp.hovered() {
        let dy = ui.input(|i| i.raw_scroll_delta.y);
        if dy > 0.0 && *value < max {
            *value += 1;
            changed = true;
        } else if dy < 0.0 && *value > min {
            *value -= 1;
            changed = true;
        }
    }

    // 값 텍스트
    paint_sharp_text(
        ui.painter(),
        Pos2::new(rect.min.x + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{}{}", *value, suffix),
        FontId::proportional(13.0),
        p.text,
    );

    // 우측 - / + 스핀 버튼
    let plus_rect = Rect::from_center_size(Pos2::new(rect.max.x - 14.0, rect.center().y), Vec2::splat(22.0));
    let minus_rect = Rect::from_center_size(Pos2::new(rect.max.x - 38.0, rect.center().y), Vec2::splat(22.0));

    let minus_resp = ui.interact(minus_rect, resp.id.with("minus"), Sense::click());
    if *value > min && minus_resp.hovered() {
        ui.painter().rect_filled(minus_rect, Rounding::same(3.0), p.control_hover);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(minus_rect.center(), Vec2::splat(10.0)),
        FluentIcon::Minus,
        if *value > min { p.text } else { p.text_muted.gamma_multiply(0.45) },
    );
    if *value > min && minus_resp.clicked() {
        *value -= 1;
        changed = true;
    }

    let plus_resp = ui.interact(plus_rect, resp.id.with("plus"), Sense::click());
    if *value < max && plus_resp.hovered() {
        ui.painter().rect_filled(plus_rect, Rounding::same(3.0), p.control_hover);
    }
    paint_icon(
        ui.painter(),
        Rect::from_center_size(plus_rect.center(), Vec2::splat(10.0)),
        FluentIcon::Plus,
        if *value < max { p.text } else { p.text_muted.gamma_multiply(0.45) },
    );
    if *value < max && plus_resp.clicked() {
        *value += 1;
        changed = true;
    }

    changed
}

/// WinUI 3 Expander (벡터 셰브론 접기/펼치기 헤더).
fn fluent_expander(ui: &mut Ui, id_salt: &str, p: &Palette, title: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(id_salt);
    let mut open = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || false));

    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(4.0), p.control_hover);
    }
    let chev = Rect::from_center_size(Pos2::new(rect.min.x + 12.0, rect.center().y), Vec2::splat(11.0));
    paint_icon(
        ui.painter(),
        chev,
        if open { FluentIcon::ChevronDown } else { FluentIcon::ChevronRight },
        p.text_muted,
    );
    paint_sharp_text(
        ui.painter(),
        Pos2::new(rect.min.x + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        p.accent,
    );

    if open {
        ui.indent(id.with("body"), |ui| {
            ui.add_space(4.0);
            body(ui);
        });
    }
}

// ---------------------------------------------------------------------------
// 상태 모델
// ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    Sessions,
    Tools,
    Settings,
}

#[derive(PartialEq, Clone, Copy)]
enum SortBy {
    Size,
    Age,
    Risk,
    Name,
}

#[derive(PartialEq, Clone, Copy)]
enum QuickFilter {
    All,
    Safe,
    Sessions,
    Cache,
    Risky,
}

#[derive(Default)]
struct DashboardStats {
    total_count: usize,
    total_bytes: u64,
    safe_count: usize,
    safe_bytes: u64,
    risky_count: usize,
    risky_bytes: u64,
    session_count: usize,
    cache_count: usize,
    pinned_count: usize,
    by_tool: Vec<(String, String, usize, u64)>,
}

#[derive(Default)]
struct ViewCache {
    valid: bool,
    indices: Vec<usize>,
    filtered_bytes: u64,
    stats: DashboardStats,
}

pub struct App {
    shared: Arc<Mutex<Shared>>,
    settings: Arc<Mutex<Settings>>,
    cmd_tx: Sender<Cmd>,
    tray: Arc<Mutex<Option<TrayIcon>>>,

    visible: bool,
    quitting: bool,
    tab: Tab,
    palette: Palette,
    theme_override: Option<String>,
    last_theme_poll: Instant,

    selected: HashSet<String>,
    focused_id: Option<String>,
    confirm_delete: bool,
    uninstall_confirm: bool,

    // 필터 & 정렬
    search: String,
    tool_filter: String,
    quick_filter: QuickFilter,
    sort: SortBy,
    sort_asc: bool,
    hide_undetected: bool,
    tool_kind_filter: String,

    // 상태 및 캐시
    status: String,
    status_is_error: bool,
    days_changed_hint: bool,
    last_seen_scan: Option<SystemTime>,
    last_seen_freed: Option<(usize, u64, usize)>,
    last_entry_len: usize,
    cache: ViewCache,
    history_cache: Vec<HistoryRecord>,
    history_loaded: bool,
}

fn tool_color(id: &str, is_dark: bool) -> Color32 {
    if is_dark {
        match id {
            "claude-code" | "claude-desktop" => Color32::from_rgb(224, 134, 98),
            "codex" => Color32::from_rgb(64, 196, 160),
            "zcode" => Color32::from_rgb(164, 148, 248),
            "opencode" => Color32::from_rgb(104, 172, 255),
            "gemini-cli" | "gemini-desktop" => Color32::from_rgb(96, 165, 250),
            "antigravity" => Color32::from_rgb(64, 214, 196),
            "deepseek" => Color32::from_rgb(129, 140, 248),
            "chatgpt-desktop" => Color32::from_rgb(74, 222, 128),
            "kimi-desktop" => Color32::from_rgb(180, 152, 252),
            "vscode" => Color32::from_rgb(96, 165, 250),
            "cursor" => Color32::from_rgb(180, 190, 204),
            "windsurf" => Color32::from_rgb(52, 211, 153),
            "trae" => Color32::from_rgb(248, 128, 128),
            "cline" => Color32::from_rgb(251, 156, 76),
            "roo-code" => Color32::from_rgb(248, 113, 113),
            "kilo-code" => Color32::from_rgb(56, 216, 240),
            _ => Color32::from_rgb(156, 163, 175),
        }
    } else {
        // 라이트 모드에서는 차분하고 대비 높은 Windows 톤
        match id {
            "claude-code" | "claude-desktop" => Color32::from_rgb(186, 86, 48),
            "codex" => Color32::from_rgb(13, 130, 100),
            "zcode" => Color32::from_rgb(104, 78, 204),
            "opencode" => Color32::from_rgb(29, 108, 206),
            "gemini-cli" | "gemini-desktop" => Color32::from_rgb(26, 115, 232),
            "antigravity" => Color32::from_rgb(15, 138, 130),
            "deepseek" => Color32::from_rgb(67, 74, 196),
            "chatgpt-desktop" => Color32::from_rgb(16, 128, 72),
            "kimi-desktop" => Color32::from_rgb(112, 72, 200),
            "vscode" => Color32::from_rgb(0, 103, 192),
            "cursor" => Color32::from_rgb(78, 88, 102),
            "windsurf" => Color32::from_rgb(14, 132, 98),
            "trae" => Color32::from_rgb(196, 56, 56),
            "cline" => Color32::from_rgb(190, 96, 20),
            "roo-code" => Color32::from_rgb(188, 44, 44),
            "kilo-code" => Color32::from_rgb(12, 126, 158),
            _ => Color32::from_rgb(100, 110, 124),
        }
    }
}

fn git_badge_colors(t: GitTone, p: &Palette) -> (Color32, Color32) {
    match t {
        GitTone::Good => (p.safe_fg, p.safe_bg),
        GitTone::Warn => (p.warn_fg, p.warn_bg),
        GitTone::Risk | GitTone::Bad => (p.danger_fg, p.danger_bg),
        GitTone::Neutral => (p.neutral_fg, p.neutral_bg),
    }
}

fn is_entry_risky(e: &SessionEntry) -> bool {
    e.git.as_ref().map(|g| g.is_risky()).unwrap_or(false)
}

fn risk_rank(e: &SessionEntry) -> u8 {
    match &e.git {
        Some(g) => match g.state {
            GitState::Diverged { .. } => 5,
            GitState::Ahead { .. } => 4,
            GitState::NoRemote => 3,
            GitState::Pushed if g.dirty_files.unwrap_or(0) > 0 => 3,
            GitState::Unknown => 2,
            GitState::NotGit => 1,
            GitState::Pushed => 0,
        },
        None => if e.category == Category::Cache { 0 } else { 1 },
    }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Arc<Mutex<Shared>>,
        settings: Arc<Mutex<Settings>>,
        cmd_tx: Sender<Cmd>,
        tray: Arc<Mutex<Option<TrayIcon>>>,
        start_visible: bool,
        initial_tab: Tab,
        theme_override: Option<String>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let theme_mode = theme_override
            .clone()
            .unwrap_or_else(|| settings.lock().unwrap().theme_mode.clone());
        let palette = build_palette(&theme_mode);
        apply_fluent_theme(&cc.egui_ctx, &palette);

        if start_visible {
            let _ = cmd_tx.send(Cmd::Rescan);
        }

        let status = if start_visible {
            String::new()
        } else {
            "트레이에서 실행 중".to_string()
        };
        Self {
            shared,
            settings,
            cmd_tx,
            tray,
            visible: start_visible,
            quitting: false,
            tab: initial_tab,
            palette,
            theme_override,
            last_theme_poll: Instant::now(),
            selected: HashSet::new(),
            focused_id: None,
            confirm_delete: false,
            uninstall_confirm: false,
            search: String::new(),
            tool_filter: "all".to_string(),
            quick_filter: QuickFilter::All,
            sort: SortBy::Size,
            sort_asc: false,
            hide_undetected: false,
            tool_kind_filter: "all".to_string(),
            status,
            status_is_error: false,
            days_changed_hint: false,
            last_seen_scan: None,
            last_seen_freed: None,
            last_entry_len: 0,
            cache: ViewCache::default(),
            history_cache: Vec::new(),
            history_loaded: false,
        }
    }

    fn sync_theme_if_needed(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.last_theme_poll.elapsed().as_secs() < 3 {
            return;
        }
        self.last_theme_poll = Instant::now();
        let mode = self
            .theme_override
            .clone()
            .unwrap_or_else(|| self.settings.lock().unwrap().theme_mode.clone());
        let next = build_palette(&mode);
        if next != self.palette {
            self.palette = next;
            apply_fluent_theme(ctx, &self.palette);
        }
    }

    fn invalidate_cache(&mut self) {
        self.cache.valid = false;
    }

    fn ensure_history_loaded(&mut self) {
        if !self.history_loaded {
            self.history_cache = crate::model::read_history();
            self.history_loaded = true;
        }
    }

    fn trigger_rescan(&mut self) {
        let _ = self.cmd_tx.send(Cmd::Rescan);
        self.days_changed_hint = false;
        self.status = "스캔 중…".to_string();
        self.status_is_error = false;
    }

    fn show_window(&mut self, ctx: &egui::Context, tab: Tab) {
        self.tab = tab;
        self.sync_theme_if_needed(ctx, true);
        if !self.visible {
            self.visible = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        let stale = {
            let sh = self.shared.lock().unwrap();
            sh.last_scan
                .map(|t| t.elapsed().unwrap_or_default().as_secs() > 300)
                .unwrap_or(true)
        };
        if stale {
            self.trigger_rescan();
        }
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.visible = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                self.show_window(ctx, Tab::Sessions);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            match ev.id().0.as_str() {
                "open" => self.show_window(ctx, Tab::Sessions),
                "settings" => self.show_window(ctx, Tab::Settings),
                "scan" => self.trigger_rescan(),
                "quit" => {
                    self.quitting = true;
                    let _ = self.cmd_tx.send(Cmd::Shutdown);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }
    }

    fn sync_from_worker(&mut self) {
        let sh = self.shared.lock().unwrap();
        let entry_len = sh.entries.len();
        let last_scan = sh.last_scan;

        if last_scan != self.last_seen_scan || entry_len != self.last_entry_len {
            let scan_changed = last_scan != self.last_seen_scan;
            self.last_seen_scan = last_scan;
            self.last_entry_len = entry_len;
            self.cache.valid = false;

            let ids: HashSet<&str> = sh.entries.iter().map(|e| e.id.as_str()).collect();
            self.selected.retain(|id| ids.contains(id.as_str()));
            if let Some(ref fid) = self.focused_id {
                if !ids.contains(fid.as_str()) {
                    self.focused_id = None;
                }
            }

            if scan_changed {
                if self.status == "스캔 중…" {
                    self.status.clear();
                }
                let count = sh.entries.len();
                let bytes: u64 = sh.entries.iter().map(|e| e.size).sum();
                if let Some(t) = self.tray.lock().unwrap().as_mut() {
                    let tip = if count > 0 {
                        format!("session-janitor · 청소 대상 {count}개 · {}", human(bytes))
                    } else {
                        "session-janitor · 청소 대상 없음".to_string()
                    };
                    let _ = t.set_tooltip(Some(tip));
                }
            }
        }

        let freed_key = sh.last_freed.as_ref().map(|f| (f.count, f.bytes, f.failed));
        if freed_key != self.last_seen_freed {
            self.last_seen_freed = freed_key;
            if let Some(rep) = &sh.last_freed {
                let how = if rep.used_trash { "휴지통으로 이동" } else { "삭제" };
                self.status = if rep.failed > 0 {
                    format!(
                        "{}개 항목 {} 완료 ({} 확보, 실패 {}개)",
                        rep.count,
                        how,
                        human(rep.bytes),
                        rep.failed
                    )
                } else {
                    format!("{}개 항목 {} 완료 ({} 확보)", rep.count, how, human(rep.bytes))
                };
                self.status_is_error = rep.failed > 0;
                self.history_loaded = false;
                self.cache.valid = false;
            }
        }
    }

    fn toggle_sort(&mut self, col: SortBy) {
        if self.sort == col {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort = col;
            // 기본 정렬 방향: 이름만 오름차순, 크기/오래된순/위험도는 내림차순(큰·오래된·위험한 것 우선)
            self.sort_asc = matches!(col, SortBy::Name);
        }
        self.invalidate_cache();
    }

    fn ensure_cache(&mut self) {
        if self.cache.valid {
            return;
        }
        let protected: HashSet<String> = self
            .settings
            .lock()
            .unwrap()
            .protected_ids
            .iter()
            .cloned()
            .collect();
        let sh = self.shared.lock().unwrap();
        let q = self.search.trim().to_lowercase();

        let mut stats = DashboardStats::default();
        let mut tool_acc: HashMap<String, (String, usize, u64)> = HashMap::new();
        let mut indices: Vec<usize> = Vec::with_capacity(sh.entries.len());
        let mut filtered_bytes = 0u64;

        for (i, e) in sh.entries.iter().enumerate() {
            if protected.contains(&e.id) {
                stats.pinned_count += 1;
                continue;
            }
            stats.total_count += 1;
            stats.total_bytes += e.size;
            if e.category == Category::Cache {
                stats.cache_count += 1;
            } else {
                stats.session_count += 1;
            }
            let safe = is_safe_recommended(e);
            let risky = is_entry_risky(e);
            if safe {
                stats.safe_count += 1;
                stats.safe_bytes += e.size;
            }
            if risky {
                stats.risky_count += 1;
                stats.risky_bytes += e.size;
            }
            let slot = tool_acc
                .entry(e.tool.clone())
                .or_insert_with(|| (e.tool_name.clone(), 0, 0));
            slot.1 += 1;
            slot.2 += e.size;

            let pass_quick = match self.quick_filter {
                QuickFilter::All => true,
                QuickFilter::Safe => safe,
                QuickFilter::Sessions => e.category == Category::Sessions,
                QuickFilter::Cache => e.category == Category::Cache,
                QuickFilter::Risky => risky,
            };
            if !pass_quick {
                continue;
            }
            if self.tool_filter != "all" && e.tool != self.tool_filter {
                continue;
            }
            if !q.is_empty()
                && !e.label.to_lowercase().contains(&q)
                && !e.tool_name.to_lowercase().contains(&q)
                && !e.path.to_string_lossy().to_lowercase().contains(&q)
            {
                continue;
            }
            indices.push(i);
            filtered_bytes += e.size;
        }

        let mut by_tool: Vec<(String, String, usize, u64)> = tool_acc
            .into_iter()
            .map(|(id, (name, n, b))| (id, name, n, b))
            .collect();
        by_tool.sort_by(|a, b| b.3.cmp(&a.3));
        stats.by_tool = by_tool;

        let asc = self.sort_asc;
        indices.sort_by(|&a, &b| {
            let ea = &sh.entries[a];
            let eb = &sh.entries[b];
            let ord = match self.sort {
                SortBy::Size => eb.size.cmp(&ea.size),
                SortBy::Age => (ea.category == Category::Cache)
                    .cmp(&(eb.category == Category::Cache))
                    .then_with(|| ea.mtime.cmp(&eb.mtime))
                    .then_with(|| eb.size.cmp(&ea.size)),
                SortBy::Risk => risk_rank(eb)
                    .cmp(&risk_rank(ea))
                    .then_with(|| eb.size.cmp(&ea.size)),
                SortBy::Name => ea.label.cmp(&eb.label),
            };
            if asc && self.sort != SortBy::Name {
                ord.reverse()
            } else if !asc && self.sort == SortBy::Name {
                ord.reverse()
            } else {
                ord
            }
        });

        self.cache = ViewCache {
            valid: true,
            indices,
            filtered_bytes,
            stats,
        };
    }

    fn select_safe_items(&mut self) {
        self.ensure_cache();
        let protected: HashSet<String> = self
            .settings
            .lock()
            .unwrap()
            .protected_ids
            .iter()
            .cloned()
            .collect();
        let sh = self.shared.lock().unwrap();
        self.selected.clear();
        let mut bytes = 0u64;
        for e in &sh.entries {
            if !protected.contains(&e.id) && is_safe_recommended(e) {
                self.selected.insert(e.id.clone());
                bytes += e.size;
            }
        }
        let n = self.selected.len();
        self.status = if n > 0 {
            format!("안전한 항목 {n}개({})를 선택했습니다. 미푸시 저장소는 제외되었습니다.", human(bytes))
        } else {
            "자동으로 선택할 안전한 항목이 없습니다.".to_string()
        };
        self.status_is_error = false;
    }

    fn deselect_risky_items(&mut self) {
        let sh = self.shared.lock().unwrap();
        let risky_ids: HashSet<&str> = sh
            .entries
            .iter()
            .filter(|e| is_entry_risky(e))
            .map(|e| e.id.as_str())
            .collect();
        let before = self.selected.len();
        self.selected.retain(|id| !risky_ids.contains(id.as_str()));
        let removed = before.saturating_sub(self.selected.len());
        if removed > 0 {
            self.status = format!("주의 항목 {removed}개를 선택에서 제외했습니다.");
            self.status_is_error = false;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_tray(ctx);
        self.sync_from_worker();
        if self.visible {
            self.sync_theme_if_needed(ctx, false);
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.quitting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_window(ctx);
            }
        }

        let scanning = self.shared.lock().unwrap().scanning;
        let repaint_ms = if scanning { 120 } else if self.visible { 350 } else { 600 };
        ctx.request_repaint_after(std::time::Duration::from_millis(repaint_ms));

        self.ensure_cache();
        let p = self.palette;

        // ---------------- 좌측 NavigationView 사이드바 ----------------
        egui::SidePanel::left("nav_pane")
            .resizable(false)
            .exact_width(198.0)
            .frame(
                Frame::none()
                    .fill(p.mica_bg)
                    .inner_margin(Margin::symmetric(10.0, 14.0)),
            )
            .show(ctx, |ui| {
                // 앱 헤더
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("session-janitor").font(bold_font(15.0)).color(p.text));
                        ui.label(
                            RichText::new(format!("버전 {}", crate::VERSION))
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                });
                ui.add_space(14.0);

                // 네비게이션 메뉴
                let cnt_badge = (self.cache.stats.total_count > 0)
                    .then(|| self.cache.stats.total_count.to_string());
                if fluent_nav_item(
                    ui,
                    &p,
                    FluentIcon::List,
                    "정리 목록",
                    cnt_badge.as_deref(),
                    self.tab == Tab::Sessions,
                )
                .clicked()
                {
                    self.tab = Tab::Sessions;
                }

                let tools_badge = {
                    let sh = self.shared.lock().unwrap();
                    let built_in: Vec<_> = sh.tools.iter().filter(|t| !t.id.starts_with("custom-")).collect();
                    if built_in.is_empty() {
                        None
                    } else {
                        let det = built_in.iter().filter(|t| t.detected).count();
                        Some(format!("{det}/{}", built_in.len()))
                    }
                };
                if fluent_nav_item(
                    ui,
                    &p,
                    FluentIcon::Tools,
                    "지원 도구",
                    tools_badge.as_deref(),
                    self.tab == Tab::Tools,
                )
                .clicked()
                {
                    self.tab = Tab::Tools;
                }

                // 하단 고정 영역 (설정 + 스캔 상태 + 지금 스캔 버튼)
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.add_space(2.0);
                    let btn_w = ui.available_width();
                    if fluent_btn_ex(
                        ui,
                        &p,
                        if scanning { "스캔 중…" } else { "지금 스캔" },
                        FluentBtn::Standard,
                        32.0,
                        btn_w,
                        !scanning,
                        Some(FluentIcon::Refresh),
                    )
                    .clicked()
                    {
                        self.trigger_rescan();
                    }
                    ui.add_space(6.0);

                    let (last_scan, next_run) = {
                        let sh = self.shared.lock().unwrap();
                        (sh.last_scan, sh.next_run)
                    };
                    if let Some(next) = next_run {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("자동 스캔  {}", next.format("%m/%d %H:%M")))
                                    .size(11.0)
                                    .color(p.text_muted),
                            );
                        });
                    }
                    if scanning {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.spinner();
                            ui.label(RichText::new("디스크 검사 중…").size(11.5).color(p.text_muted));
                        });
                    } else if let Some(t) = last_scan {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("최근 검사  {}", fmt_time(t)))
                                    .size(11.0)
                                    .color(p.text_muted),
                            );
                        });
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);

                    if fluent_nav_item(
                        ui,
                        &p,
                        FluentIcon::Settings,
                        "설정",
                        None,
                        self.tab == Tab::Settings,
                    )
                    .clicked()
                    {
                        self.tab = Tab::Settings;
                        self.ensure_history_loaded();
                    }
                });
            });

        // ---------------- 하단 상태·액션 바 ----------------
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::none()
                    .fill(p.mica_bg)
                    .inner_margin(Margin {
                        left: 20.0,
                        right: 20.0,
                        top: 9.0,
                        bottom: 10.0,
                    })
                    .stroke(Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                if self.tab == Tab::Sessions {
                    // 포커스된 항목 경로 표시줄
                    if let Some(fid) = self.focused_id.clone() {
                        let info = {
                            let sh = self.shared.lock().unwrap();
                            sh.entries.iter().find(|e| e.id == fid).map(|e| {
                                (
                                    e.path.clone(),
                                    e.is_dir,
                                    e.git.as_ref().map(|g| g.remote_url.clone()).unwrap_or_default(),
                                )
                            })
                        };
                        if let Some((path, is_dir, remote)) = info {
                            ui.horizontal(|ui| {
                                let path_str = path.to_string_lossy().into_owned();
                                ui.label(RichText::new("위치:").size(11.5).color(p.text_muted));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&path_str)
                                            .monospace()
                                            .size(11.5)
                                            .color(p.text),
                                    )
                                    .wrap_mode(TextWrapMode::Truncate),
                                );
                                if !remote.is_empty() {
                                    ui.label(RichText::new(format!("({remote})")).size(11.0).color(p.text_muted));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if fluent_subtle_btn(ui, &p, "탐색기에서 열기").clicked() {
                                        open_in_explorer(&path, is_dir);
                                    }
                                    if fluent_subtle_btn(ui, &p, "경로 복사").clicked() {
                                        ctx.copy_text(path_str);
                                        self.status = "경로를 클립보드에 복사했습니다.".to_string();
                                        self.status_is_error = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }
                    }

                    let (sel_n, sel_bytes, sel_risky) = {
                        let sh = self.shared.lock().unwrap();
                        let mut bytes = 0u64;
                        let mut risky = 0usize;
                        for e in sh.entries.iter().filter(|e| self.selected.contains(&e.id)) {
                            bytes += e.size;
                            if is_entry_risky(e) {
                                risky += 1;
                            }
                        }
                        (self.selected.len(), bytes, risky)
                    };
                    let use_trash = self.settings.lock().unwrap().use_trash;

                    ui.horizontal(|ui| {
                        if sel_n > 0 {
                            ui.label(
                                RichText::new(format!("{sel_n}개 항목 선택됨 · 확보 예정 {}", human(sel_bytes)))
                                    .strong()
                                    .size(13.0)
                                    .color(p.text),
                            );
                            if sel_risky > 0 {
                                ui.add_space(4.0);
                                Frame::none()
                                    .fill(p.danger_bg)
                                    .rounding(Rounding::same(4.0))
                                    .inner_margin(Margin::symmetric(7.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("주의 항목 {sel_risky}개 포함"))
                                                .size(11.5)
                                                .color(p.danger_fg),
                                        );
                                    });
                            }
                        } else if !self.status.is_empty() {
                            ui.label(
                                RichText::new(&self.status)
                                    .size(12.5)
                                    .color(if self.status_is_error { p.danger_fg } else { p.safe_fg }),
                            );
                        } else {
                            ui.label(
                                RichText::new("항목을 클릭해 선택하거나 상단 '안전 항목 선택'을 이용하세요.")
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = if use_trash {
                                if sel_n > 0 {
                                    format!("휴지통으로 이동 ({})", human(sel_bytes))
                                } else {
                                    "휴지통으로 이동".to_string()
                                }
                            } else if sel_n > 0 {
                                format!("선택 항목 삭제 ({})", human(sel_bytes))
                            } else {
                                "선택 항목 삭제".to_string()
                            };
                            let clicked = if use_trash {
                                fluent_accent_button(ui, &p, &label, sel_n > 0).clicked()
                            } else {
                                fluent_danger_button(ui, &p, &label, sel_n > 0).clicked()
                            };
                            if clicked {
                                self.confirm_delete = true;
                            }
                            if sel_n > 0 && fluent_btn(ui, &p, "선택 해제").clicked() {
                                self.selected.clear();
                            }
                            if sel_risky > 0 && fluent_btn(ui, &p, "주의 항목 제외").clicked() {
                                self.deselect_risky_items();
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        if !self.status.is_empty() {
                            ui.label(
                                RichText::new(&self.status)
                                    .size(12.5)
                                    .color(if self.status_is_error { p.danger_fg } else { p.safe_fg }),
                            );
                        } else {
                            let days = self.settings.lock().unwrap().days;
                            ui.label(
                                RichText::new(format!("기준 기간 {days}일 · 모든 변경 사항은 자동으로 저장됩니다."))
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if fluent_btn(ui, &p, "정리 목록으로 돌아가기").clicked() {
                                self.tab = Tab::Sessions;
                            }
                        });
                    });
                }
            });

        // ---------------- 메인 컨텐츠 영역 (Windows 11 둥근 레이어) ----------------
        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(p.content_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(22.0, 16.0)),
            )
            .show(ctx, |ui| match self.tab {
                Tab::Sessions => self.draw_sessions(ui),
                Tab::Tools => self.draw_tools(ui),
                Tab::Settings => self.draw_settings(ui),
            });

        if self.confirm_delete {
            self.draw_confirm(ctx);
        }
        if self.uninstall_confirm {
            self.draw_uninstall_confirm(ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// 1. 정리 목록 (Windows 탐색기형 ListView + Fluent 요약 카드)
// ---------------------------------------------------------------------------

impl App {
    fn draw_sessions(&mut self, ui: &mut Ui) {
        self.ensure_cache();
        let p = self.palette;
        let days = self.settings.lock().unwrap().days;

        // 페이지 타이틀
        ui.horizontal(|ui| {
            ui.label(RichText::new("정리 목록").font(bold_font(20.0)).color(p.text));
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{days}일 이상 미사용 세션 및 캐시"))
                    .size(12.5)
                    .color(p.text_muted),
            );
        });
        ui.add_space(10.0);

        let raw_total = self.shared.lock().unwrap().entries.len();
        if raw_total == 0 {
            let (scanning, last_scan, errors) = {
                let sh = self.shared.lock().unwrap();
                (sh.scanning, sh.last_scan, sh.errors.clone())
            };
            ui.vertical_centered(|ui| {
                ui.add_space(72.0);
                if scanning {
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(RichText::new("디스크와 Git 저장소 상태를 검사하고 있습니다…").size(14.5));
                } else if last_scan.is_none() {
                    ui.label(RichText::new("스캔 결과가 아직 없습니다.").size(14.5).color(p.text_muted));
                    ui.add_space(8.0);
                    if fluent_accent_button(ui, &p, "지금 스캔", true).clicked() {
                        self.trigger_rescan();
                    }
                } else {
                    ui.label(RichText::new("정리할 오래된 항목이 없습니다").strong().size(16.5).color(p.text));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("최근 {days}일 동안 미사용 상태인 세션과 캐시가 없습니다."))
                            .color(p.text_muted),
                    );
                }
                for err in errors.iter().take(3) {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.0).color(p.danger_fg));
                }
            });
            return;
        }

        // ---- 상단 요약 카드 3개 (WinUI Surface Card) ----
        let avail_w = ui.available_width();
        let gap = 10.0;
        let card_w = ((avail_w - gap * 2.0) / 3.0).max(180.0);
        let mut click_select_safe = false;
        let mut click_show_risky = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let card = || {
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(14.0, 10.0))
            };

            // 카드 1: 총 회수 가능 용량
            ui.allocate_ui_with_layout(
                Vec2::new(card_w, 86.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    card().show(ui, |ui| {
                        ui.set_width((card_w - 28.0).max(120.0));
                        ui.set_min_height(64.0);
                        ui.label(RichText::new("총 확보 가능 용량").size(12.0).color(p.text_muted));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(human(self.cache.stats.total_bytes))
                                    .font(bold_font(20.0))
                                    .color(p.text),
                            );
                            ui.label(
                                RichText::new(format!("{}개 항목", self.cache.stats.total_count))
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                        });
                        if self.cache.stats.total_bytes > 0 {
                            ui.add_space(4.0);
                            let bar_w = ui.available_width();
                            let (bar_rect, bar_resp) =
                                ui.allocate_exact_size(Vec2::new(bar_w, 5.0), Sense::hover());
                            ui.painter().rect_filled(bar_rect, Rounding::same(2.5), p.neutral_bg);
                            let mut x = bar_rect.min.x;
                            let total_f = self.cache.stats.total_bytes as f32;
                            for (tid, _, _, b) in self.cache.stats.by_tool.iter().take(6) {
                                let w = (*b as f32 / total_f) * bar_w;
                                if w >= 2.0 {
                                    let seg = Rect::from_min_max(
                                        Pos2::new(x, bar_rect.min.y),
                                        Pos2::new((x + w - 1.0).min(bar_rect.max.x), bar_rect.max.y),
                                    );
                                    ui.painter().rect_filled(seg, Rounding::same(2.0), tool_color(tid, p.is_dark));
                                    x += w;
                                }
                            }
                            if bar_resp.hovered() {
                                let tip = self
                                    .cache
                                    .stats
                                    .by_tool
                                    .iter()
                                    .take(6)
                                    .map(|(_, name, n, b)| format!("{name}: {n}개 ({})", human(*b)))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                bar_resp.on_hover_text(tip);
                            }
                        }
                    });
                },
            );

            // 카드 2: 안전 정리 추천
            ui.allocate_ui_with_layout(
                Vec2::new(card_w, 86.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    card().show(ui, |ui| {
                        ui.set_width((card_w - 28.0).max(120.0));
                        ui.set_min_height(64.0);
                        ui.horizontal(|ui| {
                            let (cr, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                            paint_icon(ui.painter(), cr, FluentIcon::Check, p.safe_fg);
                            ui.label(RichText::new("안전 정리 추천").size(12.0).color(p.safe_fg));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if fluent_btn_ex(
                                    ui,
                                    &p,
                                    "안전 항목 선택",
                                    FluentBtn::Accent,
                                    26.0,
                                    0.0,
                                    self.cache.stats.safe_count > 0,
                                    None,
                                )
                                .on_hover_text("푸시된 저장소, 안전한 캐시, 오래된 대화 로그만 선택합니다")
                                .clicked()
                                {
                                    click_select_safe = true;
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(human(self.cache.stats.safe_bytes))
                                    .font(bold_font(20.0))
                                    .color(p.text),
                            );
                            ui.label(
                                RichText::new(format!("{}개 항목", self.cache.stats.safe_count))
                                    .size(12.0)
                                    .color(p.text_muted),
                            );
                        });
                    });
                },
            );

            // 카드 3: 주의 항목
            ui.allocate_ui_with_layout(
                Vec2::new(card_w, 86.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    card().show(ui, |ui| {
                        ui.set_width((card_w - 28.0).max(120.0));
                        ui.set_min_height(64.0);
                        let has_risky = self.cache.stats.risky_count > 0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("주의 (미푸시·변경)")
                                    .size(12.0)
                                    .color(if has_risky { p.danger_fg } else { p.text_muted }),
                            );
                            if has_risky {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if fluent_btn_compact(ui, &p, "목록 보기").clicked() {
                                        click_show_risky = true;
                                    }
                                });
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if has_risky {
                                    format!("{}개", self.cache.stats.risky_count)
                                } else {
                                    "없음".to_string()
                                })
                                .font(bold_font(20.0))
                                .color(if has_risky { p.danger_fg } else { p.safe_fg }),
                            );
                            if has_risky {
                                ui.label(
                                    RichText::new(human(self.cache.stats.risky_bytes))
                                        .size(12.0)
                                        .color(p.text_muted),
                                );
                            }
                        });
                    });
                },
            );
        });

        if click_select_safe {
            self.select_safe_items();
        }
        if click_show_risky {
            self.quick_filter = QuickFilter::Risky;
            self.tool_filter = "all".to_string();
            self.invalidate_cache();
            self.ensure_cache();
        }

        // ---- 보호 중 항목 접기 바 ----
        if self.cache.stats.pinned_count > 0 {
            ui.add_space(6.0);
            let pinned: Vec<(String, String, u64)> = {
                let sh = self.shared.lock().unwrap();
                let s = self.settings.lock().unwrap();
                sh.entries
                    .iter()
                    .filter(|e| s.is_protected(&e.id))
                    .map(|e| (e.id.clone(), e.label.clone(), e.size))
                    .collect()
            };
            let mut unpin_id: Option<String> = None;
            fluent_expander(
                ui,
                "pinned_expander",
                &p,
                &format!("보호된 항목 {}개 (목록·삭제·자동 정리에서 제외됨)", pinned.len()),
                |ui| {
                    for (id, label, size) in &pinned {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(12.5).color(p.text));
                            ui.label(RichText::new(human(*size)).size(12.0).color(p.text_muted));
                            if fluent_subtle_btn(ui, &p, "보호 해제").clicked() {
                                unpin_id = Some(id.clone());
                            }
                        });
                    }
                },
            );
            if let Some(id) = unpin_id {
                {
                    let mut s = self.settings.lock().unwrap();
                    s.set_protected(&id, false);
                    s.save();
                }
                self.invalidate_cache();
                self.ensure_cache();
            }
        }

        ui.add_space(8.0);

        // ---- Fluent Pivot 필터 바 + 검색/도구 콤보박스 ----
        let mut filter_changed = false;
        ui.horizontal(|ui| {
            let pivots = [
                (QuickFilter::All, format!("전체 ({})", self.cache.stats.total_count)),
                (QuickFilter::Safe, format!("안전 추천 ({})", self.cache.stats.safe_count)),
                (QuickFilter::Sessions, format!("세션 ({})", self.cache.stats.session_count)),
                (QuickFilter::Cache, format!("캐시 ({})", self.cache.stats.cache_count)),
                (QuickFilter::Risky, format!("주의 ({})", self.cache.stats.risky_count)),
            ];
            for (qf, label) in pivots {
                if fluent_pivot(ui, &p, &label, self.quick_filter == qf).clicked() && self.quick_filter != qf {
                    self.quick_filter = qf;
                    filter_changed = true;
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // WinUI 3 AutoSuggestBox 스타일 검색창
                if fluent_search_box(ui, &p, &mut self.search, "이름 또는 경로 검색", 172.0) {
                    filter_changed = true;
                }

                ui.add_space(4.0);

                // WinUI 3 ComboBox 도구 필터
                let mut tool_opts: Vec<(String, String)> = Vec::with_capacity(self.cache.stats.by_tool.len() + 1);
                tool_opts.push(("all".to_string(), "모든 도구".to_string()));
                for (id, name, cnt, _) in &self.cache.stats.by_tool {
                    tool_opts.push((id.clone(), format!("{name} ({cnt})")));
                }
                if fluent_dropdown(ui, "tool_dropdown", &p, 134.0, &mut self.tool_filter, &tool_opts) {
                    filter_changed = true;
                }
            });
        });

        if filter_changed {
            self.invalidate_cache();
            self.ensure_cache();
        }

        ui.add_space(6.0);

        // ---- Windows 탐색기형 ListView 테이블 (클릭 정렬 헤더) ----
        const COL_DATE: f32 = 108.0;
        const COL_AGE: f32 = 52.0;
        const COL_GIT: f32 = 108.0;
        const COL_SIZE: f32 = 76.0;
        const COL_ACT: f32 = 58.0;
        const RIGHT_TOTAL: f32 = COL_DATE + COL_AGE + COL_GIT + COL_SIZE + COL_ACT + 52.0;

        let table_w = ui.available_width();
        let left_w = (table_w - RIGHT_TOTAL).max(170.0);
        let mut clicked_sort: Option<SortBy> = None;

        Frame::none()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(6.0))
            .show(ui, |ui| {
                // 헤더 행
                Frame::none()
                    .fill(p.row_alt)
                    .rounding(Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 })
                    .inner_margin(Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width(table_w - 18.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, 20.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    let (sel_in_view, total_in_view) = {
                                        let sh = self.shared.lock().unwrap();
                                        let sel = self
                                            .cache
                                            .indices
                                            .iter()
                                            .filter(|&&i| self.selected.contains(&sh.entries[i].id))
                                            .count();
                                        (sel, self.cache.indices.len())
                                    };
                                    let hdr_state = if total_in_view == 0 || sel_in_view == 0 {
                                        CheckState::Unchecked
                                    } else if sel_in_view == total_in_view {
                                        CheckState::Checked
                                    } else {
                                        CheckState::Indeterminate
                                    };
                                    if fluent_checkbox_tristate(ui, &p, hdr_state, None)
                                        .on_hover_text("현재 목록 전체 선택/해제")
                                        .clicked()
                                    {
                                        let sh = self.shared.lock().unwrap();
                                        if hdr_state == CheckState::Checked {
                                            for &i in &self.cache.indices {
                                                self.selected.remove(&sh.entries[i].id);
                                            }
                                        } else {
                                            for &i in &self.cache.indices {
                                                self.selected.insert(sh.entries[i].id.clone());
                                            }
                                        }
                                    }
                                    let name_hdr = sort_header_label("이름", self.sort == SortBy::Name, self.sort_asc);
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{name_hdr}  ({}개 · {})",
                                                    self.cache.indices.len(),
                                                    human(self.cache.filtered_bytes)
                                                ))
                                                .size(12.0)
                                                .color(p.text_muted),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        clicked_sort = Some(SortBy::Name);
                                    }
                                },
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                static_header(ui, "작업", COL_ACT, p.text_muted);
                                if sortable_header(
                                    ui,
                                    "크기",
                                    COL_SIZE,
                                    self.sort == SortBy::Size,
                                    self.sort_asc,
                                    &p,
                                ) {
                                    clicked_sort = Some(SortBy::Size);
                                }
                                if sortable_header(
                                    ui,
                                    "Git 상태",
                                    COL_GIT,
                                    self.sort == SortBy::Risk,
                                    self.sort_asc,
                                    &p,
                                ) {
                                    clicked_sort = Some(SortBy::Risk);
                                }
                                if sortable_header(
                                    ui,
                                    "미사용",
                                    COL_AGE,
                                    self.sort == SortBy::Age,
                                    self.sort_asc,
                                    &p,
                                ) {
                                    clicked_sort = Some(SortBy::Age);
                                }
                                static_header(ui, "마지막 수정", COL_DATE, p.text_muted);
                            });
                        });
                    });

                // 얇은 구분선
                let sep_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 1.0));
                ui.painter().rect_filled(sep_rect, Rounding::ZERO, p.border);
                ui.advance_cursor_after_rect(sep_rect);

                if self.cache.indices.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(48.0);
                        ui.label(RichText::new("조건에 맞는 항목이 없습니다.").size(13.5).color(p.text_muted));
                        ui.add_space(8.0);
                        if fluent_btn(ui, &p, "필터 초기화").clicked() {
                            self.quick_filter = QuickFilter::All;
                            self.tool_filter = "all".to_string();
                            self.search.clear();
                            self.invalidate_cache();
                        }
                        ui.add_space(48.0);
                    });
                    return;
                }

                let mut pin_requested: Option<String> = None;
                let row_h = 32.0;
                let total_rows = self.cache.indices.len();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, total_rows, |ui, range| {
                        let sh = self.shared.lock().unwrap();
                        for row in range {
                            let i = self.cache.indices[row];
                            let entry = &sh.entries[i];
                            let is_sel = self.selected.contains(&entry.id);
                            let is_risky = is_entry_risky(entry);
                            let is_safe = is_safe_recommended(entry);

                            let row_rect = Rect::from_min_size(
                                ui.cursor().min,
                                Vec2::new(ui.available_width(), row_h),
                            );
                            let hovered = ui.rect_contains_pointer(row_rect);

                            let bg = if is_sel {
                                p.row_selected
                            } else if hovered {
                                p.row_hover
                            } else if row % 2 == 1 {
                                p.row_alt
                            } else {
                                Color32::TRANSPARENT
                            };
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(row_rect, Rounding::ZERO, bg);
                            }
                            // 행 하단 얇은 구분선 (탐색기 상세 보기 스타일)
                            ui.painter().line_segment(
                                [
                                    Pos2::new(row_rect.min.x, row_rect.max.y),
                                    Pos2::new(row_rect.max.x, row_rect.max.y),
                                ],
                                Stroke::new(0.5_f32, p.border.gamma_multiply(0.6)),
                            );

                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), row_h),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add_space(8.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new((left_w - 8.0).max(150.0), row_h),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let mut checked = is_sel;
                                            if fluent_checkbox(ui, &p, &mut checked, None) {
                                                if checked {
                                                    self.selected.insert(entry.id.clone());
                                                } else {
                                                    self.selected.remove(&entry.id);
                                                }
                                                self.focused_id = Some(entry.id.clone());
                                            }

                                            // 도구 배지 (차분한 Windows 톤)
                                            let tcol = tool_color(&entry.tool, p.is_dark);
                                            let (trect, _) = ui.allocate_exact_size(Vec2::new(66.0, 19.0), Sense::hover());
                                            let tbg = if p.is_dark {
                                                tcol.gamma_multiply(0.22)
                                            } else {
                                                Color32::from_rgba_unmultiplied(tcol.r(), tcol.g(), tcol.b(), 26)
                                            };
                                            ui.painter().rect_filled(trect, Rounding::same(3.0), tbg);
                                            paint_sharp_text(
                                                ui.painter(),
                                                trect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                chip_text(&entry.tool),
                                                FontId::proportional(11.5),
                                                tcol,
                                            );

                                            // 항목 이름 (클릭으로 선택 토글 + 하단 위치 표시)
                                            let label_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(&entry.label).size(12.5).color(p.text),
                                                )
                                                .wrap_mode(TextWrapMode::Truncate)
                                                .sense(Sense::click()),
                                            );
                                            if label_resp.clicked() {
                                                if is_sel {
                                                    self.selected.remove(&entry.id);
                                                } else {
                                                    self.selected.insert(entry.id.clone());
                                                }
                                                self.focused_id = Some(entry.id.clone());
                                            }
                                            label_resp.on_hover_text(format!(
                                                "{}\n\n도구: {}\n분류: {}\n삭제 방식: {}{}\n마지막 수정: {}",
                                                entry.path.display(),
                                                entry.tool_name,
                                                if is_risky {
                                                    "주의 (미푸시 또는 변경됨)"
                                                } else if is_safe {
                                                    "안전 정리 추천"
                                                } else {
                                                    "확인 필요 (Git 저장소 없음)"
                                                },
                                                if entry.clean_contents { "내용물만 삭제 (폴더 유지)" } else { "항목 삭제" },
                                                if !entry.extra_paths.is_empty() {
                                                    format!(" + 첨부 폴더 {}개", entry.extra_paths.len())
                                                } else {
                                                    String::new()
                                                },
                                                fmt_time(entry.mtime),
                                            ));
                                        },
                                    );

                                    // 오른쪽 고정 열
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.add_space(6.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(COL_ACT, row_h),
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if fluent_icon_btn(ui, &p, FluentIcon::Folder, "탐색기에서 열기").clicked() {
                                                    open_in_explorer(&entry.path, entry.is_dir);
                                                }
                                                if fluent_icon_btn(
                                                    ui,
                                                    &p,
                                                    FluentIcon::Pin,
                                                    "보호 — 목록·삭제·자동 정리에서 제외",
                                                )
                                                .clicked()
                                                {
                                                    pin_requested = Some(entry.id.clone());
                                                }
                                            },
                                        );

                                        row_text_col(ui, human(entry.size), COL_SIZE, row_h, true, p.text);

                                        // Git 상태 배지
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(COL_GIT, row_h),
                                            Layout::centered_and_justified(egui::Direction::LeftToRight),
                                            |ui| {
                                                let (label, tone, tip) = match &entry.git {
                                                    Some(g) => (g.label(), g.tone(), g.tooltip()),
                                                    None if entry.category == Category::Cache => (
                                                        "캐시".to_string(),
                                                        GitTone::Good,
                                                        "안전한 화이트리스트 캐시 (대화 데이터 제외)".to_string(),
                                                    ),
                                                    None => (
                                                        "파일 세션".to_string(),
                                                        GitTone::Neutral,
                                                        "단일 대화 로그 파일".to_string(),
                                                    ),
                                                };
                                                let (fg, bg) = git_badge_colors(tone, &p);
                                                let (grect, gresp) = ui.allocate_exact_size(
                                                    Vec2::new(COL_GIT - 8.0, 20.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(grect, Rounding::same(3.0), bg);
                                                if let Some(rest) = label.strip_prefix("✓ ") {
                                                    let galley = ui.painter().layout_no_wrap(
                                                        rest.to_string(),
                                                        FontId::proportional(11.5),
                                                        fg,
                                                    );
                                                    let total_w = 13.0 + galley.size().x;
                                                    let sx = grect.center().x - total_w * 0.5;
                                                    paint_icon(
                                                        ui.painter(),
                                                        Rect::from_center_size(
                                                            Pos2::new(sx + 5.0, grect.center().y),
                                                            Vec2::splat(10.5),
                                                        ),
                                                        FluentIcon::Check,
                                                        fg,
                                                    );
                                                    paint_sharp_galley(
                                                        ui.painter(),
                                                        Pos2::new(sx + 13.0, grect.center().y - galley.size().y * 0.5),
                                                        galley,
                                                        fg,
                                                    );
                                                } else {
                                                    paint_sharp_text(
                                                        ui.painter(),
                                                        grect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        label,
                                                        FontId::proportional(11.5),
                                                        fg,
                                                    );
                                                }
                                                gresp.on_hover_text(tip);
                                            },
                                        );

                                        let age_txt = if entry.category == Category::Cache {
                                            "상시".to_string()
                                        } else {
                                            format!("{}일", entry.age_days)
                                        };
                                        row_text_col(ui, age_txt, COL_AGE, row_h, false, p.text_muted);
                                        row_text_col(ui, fmt_time(entry.mtime), COL_DATE, row_h, false, p.text_muted);
                                    });
                                },
                            );
                        }
                    });

                if let Some(id) = pin_requested {
                    {
                        let mut s = self.settings.lock().unwrap();
                        s.set_protected(&id, true);
                        s.save();
                    }
                    self.selected.remove(&id);
                    if self.focused_id.as_deref() == Some(id.as_str()) {
                        self.focused_id = None;
                    }
                    self.status = "선택한 항목을 보호 목록에 추가했습니다.".to_string();
                    self.status_is_error = false;
                    self.invalidate_cache();
                }
            });

        if let Some(col) = clicked_sort {
            self.toggle_sort(col);
        }
    }

    // ---- WinUI 3 ContentDialog: 삭제 확인 ----
    fn draw_confirm(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let (n, bytes, use_trash, risky_list, tool_summary) = {
            let sh = self.shared.lock().unwrap();
            let mut bytes = 0u64;
            let mut risky_list: Vec<(String, String)> = Vec::new();
            let mut by_tool: HashMap<String, (usize, u64)> = HashMap::new();
            for e in sh.entries.iter().filter(|e| self.selected.contains(&e.id)) {
                bytes += e.size;
                let slot = by_tool.entry(e.tool_name.clone()).or_insert((0, 0));
                slot.0 += 1;
                slot.1 += e.size;
                if let Some(g) = &e.git {
                    if g.is_risky() {
                        risky_list.push((e.label.clone(), g.label()));
                    }
                }
            }
            let mut ts: Vec<(String, usize, u64)> = by_tool.into_iter().map(|(k, (c, b))| (k, c, b)).collect();
            ts.sort_by(|a, b| b.2.cmp(&a.2));
            (
                self.selected.len(),
                bytes,
                self.settings.lock().unwrap().use_trash,
                risky_list,
                ts,
            )
        };

        // 반투명 모달 배경
        draw_modal_backdrop(ctx, p.is_dark);

        let mut action: Option<bool> = None;
        let mut exclude_risky = false;

        egui::Window::new("delete_dialog")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_width(450.0)
            .max_width(450.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .rounding(Rounding::same(8.0))
                    .shadow(ctx.style().visuals.window_shadow),
            )
            .show(ctx, |ui| {
                // 본문
                Frame::none().inner_margin(Margin::symmetric(22.0, 18.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(if use_trash {
                            "선택한 항목을 휴지통으로 이동할까요?"
                        } else {
                            "선택한 항목을 영구 삭제할까요?"
                        })
                        .strong()
                        .size(16.5)
                        .color(p.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "총 {n}개 항목 · 약 {} 확보 예정",
                            human(bytes)
                        ))
                        .size(13.0)
                        .color(p.text_muted),
                    );
                    ui.add_space(10.0);

                    // 도구별 요약 박스
                    Frame::none()
                        .fill(p.content_bg)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .rounding(Rounding::same(5.0))
                        .inner_margin(Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for (name, cnt, sz) in tool_summary.iter().take(5) {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(name).size(12.5).color(p.text));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{cnt}개 · {}", human(*sz)))
                                                .size(12.0)
                                                .color(p.text_muted),
                                        );
                                    });
                                });
                            }
                            if tool_summary.len() > 5 {
                                ui.label(
                                    RichText::new(format!("외 {}개 도구", tool_summary.len() - 5))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            }
                        });

                    // Windows InfoBar 스타일 경고 (미푸시 항목 포함 시)
                    if !risky_list.is_empty() {
                        ui.add_space(10.0);
                        Frame::none()
                            .fill(p.danger_bg)
                            .stroke(Stroke::new(1.0_f32, p.danger_fg.gamma_multiply(0.4)))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(Margin::symmetric(12.0, 9.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(ui.painter(), r, FluentIcon::Warning, p.danger_fg);
                                    ui.label(
                                        RichText::new(format!(
                                            "GitHub에 푸시되지 않은 항목 {}개가 포함되어 있습니다",
                                            risky_list.len()
                                        ))
                                        .strong()
                                        .size(12.5)
                                        .color(p.danger_fg),
                                    );
                                });
                                ui.add_space(3.0);
                                for (lbl, git_lbl) in risky_list.iter().take(4) {
                                    ui.label(
                                        RichText::new(format!("• [{git_lbl}] {lbl}"))
                                            .size(11.5)
                                            .color(p.text),
                                    );
                                }
                                if risky_list.len() > 4 {
                                    ui.label(
                                        RichText::new(format!("외 {}개 항목", risky_list.len() - 4))
                                            .size(11.0)
                                            .color(p.text_muted),
                                    );
                                }
                                ui.add_space(6.0);
                                if fluent_btn_compact(
                                    ui,
                                    &p,
                                    &format!("주의 항목 {}개 제외하고 안전 항목만 남기기", risky_list.len()),
                                )
                                .clicked()
                                {
                                    exclude_risky = true;
                                }
                            });
                    }

                    ui.add_space(8.0);
                    if use_trash {
                        ui.label(
                            RichText::new("휴지통으로 이동되므로 필요 시 Windows 휴지통에서 복구할 수 있습니다.")
                                .size(11.5)
                                .color(p.safe_fg),
                        );
                    } else {
                        ui.label(
                            RichText::new("영구 삭제 후에는 복구할 수 없습니다. 휴지통 사용은 설정에서 켤 수 있습니다.")
                                .size(11.5)
                                .color(p.warn_fg),
                        );
                    }
                });

                // WinUI 3 ContentDialog 하단 버튼 스트립
                Frame::none()
                    .fill(p.mica_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding { nw: 0.0, ne: 0.0, sw: 8.0, se: 8.0 })
                    .inner_margin(Margin::symmetric(22.0, 14.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if fluent_btn_ex(ui, &p, "취소", FluentBtn::Standard, 32.0, 96.0, true, None).clicked() {
                                action = Some(false);
                            }
                            let confirm_label = if use_trash { "휴지통으로 이동" } else { "영구 삭제" };
                            let kind = if use_trash { FluentBtn::Accent } else { FluentBtn::Danger };
                            if fluent_btn_ex(ui, &p, confirm_label, kind, 32.0, 114.0, true, None).clicked() {
                                action = Some(true);
                            }
                        });
                    });
            });

        if exclude_risky {
            self.deselect_risky_items();
            if self.selected.is_empty() {
                self.confirm_delete = false;
            }
        }
        if let Some(ok) = action {
            if ok && !self.selected.is_empty() {
                let ids: Vec<String> = self.selected.iter().cloned().collect();
                let _ = self.cmd_tx.send(Cmd::Delete { ids });
                self.selected.clear();
                self.status = "삭제를 진행하는 중…".to_string();
                self.status_is_error = false;
            }
            self.confirm_delete = false;
        }
    }
}

fn draw_modal_backdrop(ctx: &egui::Context, is_dark: bool) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), Sense::click());
            let alpha = if is_dark { 130 } else { 75 };
            ui.painter()
                .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(alpha));
            let _ = resp;
        });
}

fn sort_header_label(title: &str, active: bool, asc: bool) -> String {
    if !active {
        title.to_string()
    } else if asc {
        format!("{title} ▲")
    } else {
        format!("{title} ▼")
    }
}

fn static_header(ui: &mut Ui, title: &str, width: f32, color: Color32) {
    ui.allocate_ui_with_layout(Vec2::new(width, 20.0), Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(title).size(12.0).color(color));
    });
}

fn sortable_header(ui: &mut Ui, title: &str, width: f32, active: bool, asc: bool, p: &Palette) -> bool {
    let mut clicked = false;
    ui.allocate_ui_with_layout(Vec2::new(width, 20.0), Layout::right_to_left(Align::Center), |ui| {
        let lbl = sort_header_label(title, active, asc);
        let col = if active { p.text } else { p.text_muted };
        if ui
            .add(egui::Label::new(RichText::new(lbl).size(12.0).color(col)).sense(Sense::click()))
            .clicked()
        {
            clicked = true;
        }
    });
    clicked
}

fn row_text_col(ui: &mut Ui, text: String, width: f32, row_h: f32, strong: bool, color: Color32) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, row_h),
        Layout::right_to_left(Align::Center),
        |ui| {
            let rt = if strong {
                RichText::new(text).font(bold_font(12.5)).color(color)
            } else {
                RichText::new(text).size(12.5).color(color)
            };
            ui.label(rt);
        },
    );
}

fn open_in_explorer(path: &std::path::Path, is_dir: bool) {
    let _ = if is_dir {
        std::process::Command::new("explorer").arg(path).spawn()
    } else {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
    };
}

fn chip_text(tool: &str) -> &'static str {
    match tool {
        "claude-code" => "Claude",
        "claude-desktop" => "C.Desk",
        "codex" => "Codex",
        "zcode" => "ZCode",
        "opencode" => "OpenCode",
        "gemini-cli" => "Gemini",
        "gemini-desktop" => "G.Desk",
        "antigravity" => "Antigrav",
        "deepseek" => "DeepSeek",
        "chatgpt-desktop" => "ChatGPT",
        "kimi-desktop" => "Kimi",
        "vscode" => "VS Code",
        "cursor" => "Cursor",
        "windsurf" => "Windsurf",
        "trae" => "Trae",
        "cline" => "Cline",
        "roo-code" => "Roo",
        "kilo-code" => "Kilo",
        t if t.starts_with("custom") => "사용자",
        _ => "기타",
    }
}

// ---------------------------------------------------------------------------
// 2. 지원 도구 탭 (Windows 11 설정형 카드 목록 + 토글 스위치)
// ---------------------------------------------------------------------------

impl App {
    fn draw_tools(&mut self, ui: &mut Ui) {
        let p = self.palette;

        ui.label(RichText::new("지원 도구").font(bold_font(20.0)).color(p.text));
        ui.label(
            RichText::new("스캔 및 정리 대상에 포함할 AI 코딩 도구를 개별적으로 켜거나 끌 수 있습니다.")
                .size(12.5)
                .color(p.text_muted),
        );
        ui.add_space(10.0);

        let tools: Vec<(String, String, String, bool, Vec<String>)> = {
            let sh = self.shared.lock().unwrap();
            sh.tools
                .iter()
                .filter(|t| !t.id.starts_with("custom-"))
                .map(|t| (t.id.clone(), t.name.clone(), t.kind.clone(), t.detected, t.roots.clone()))
                .collect()
        };

        if tools.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                if self.shared.lock().unwrap().scanning {
                    ui.spinner();
                    ui.label("도구를 탐지하는 중…");
                } else {
                    ui.label("스캔 후 지원 도구 목록이 표시됩니다.");
                    ui.add_space(6.0);
                    if fluent_accent_button(ui, &p, "지금 스캔", true).clicked() {
                        self.trigger_rescan();
                    }
                }
            });
            return;
        }

        let disabled_set: HashSet<String> = self
            .settings
            .lock()
            .unwrap()
            .disabled_tools
            .iter()
            .cloned()
            .collect();

        let mut counts: HashMap<String, (usize, u64)> = HashMap::new();
        let mut max_tool_bytes = 1u64;
        {
            let sh = self.shared.lock().unwrap();
            for e in &sh.entries {
                let slot = counts.entry(e.tool.clone()).or_insert((0, 0));
                slot.0 += 1;
                slot.1 += e.size;
                if slot.1 > max_tool_bytes {
                    max_tool_bytes = slot.1;
                }
            }
        }

        let detected_n = tools.iter().filter(|(_, _, _, d, _)| *d).count();
        let enabled_n = tools.iter().filter(|(id, _, _, _, _)| !disabled_set.contains(id)).count();

        ui.horizontal(|ui| {
            for (k, label) in [
                ("all", "전체"),
                ("CLI", "CLI"),
                ("Desktop", "데스크톱"),
                ("IDE", "IDE"),
                ("Ext", "확장"),
            ] {
                if fluent_pivot(ui, &p, label, self.tool_kind_filter == k).clicked() {
                    self.tool_kind_filter = k.to_string();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if fluent_btn_compact(ui, &p, "모두 끄기").clicked() {
                    {
                        let mut s = self.settings.lock().unwrap();
                        s.disabled_tools = tools.iter().map(|(id, _, _, _, _)| id.clone()).collect();
                        s.save();
                    }
                    self.trigger_rescan();
                }
                if fluent_btn_compact(ui, &p, "모두 켜기").clicked() {
                    {
                        let mut s = self.settings.lock().unwrap();
                        s.disabled_tools.clear();
                        s.save();
                    }
                    self.trigger_rescan();
                }
                fluent_checkbox(ui, &p, &mut self.hide_undetected, Some("미감지 숨기기"));
                ui.label(
                    RichText::new(format!("감지 {detected_n} · 활성 {enabled_n}"))
                        .size(12.0)
                        .color(p.text_muted),
                );
            });
        });
        ui.add_space(8.0);

        let rows: Vec<(String, String, String, bool, Vec<String>)> = tools
            .into_iter()
            .filter(|(_, _, kind, detected, _)| {
                (!self.hide_undetected || *detected)
                    && (self.tool_kind_filter == "all" || self.tool_kind_filter == *kind)
            })
            .collect();

        let mut toggle_tool: Option<(String, bool)> = None;
        let mut jump_to_tool: Option<String> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (id, name, kind, detected, roots) in &rows {
                    let mut enabled = !disabled_set.contains(id);
                    let (cnt, bytes) = counts.get(id).copied().unwrap_or((0, 0));

                    Frame::none()
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .rounding(Rounding::same(5.0))
                        .inner_margin(Margin::symmetric(14.0, 9.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // 종류 배지
                                Frame::none()
                                    .fill(p.neutral_bg)
                                    .rounding(Rounding::same(3.0))
                                    .inner_margin(Margin::symmetric(6.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(48.0);
                                        ui.label(
                                            RichText::new(kind.as_str())
                                                .size(11.0)
                                                .color(p.neutral_fg),
                                        );
                                    });

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        let name_resp = ui.label(
                                            RichText::new(name.as_str())
                                                .size(13.5)
                                                .color(if *detected && enabled { p.text } else { p.text_muted }),
                                        );
                                        if !roots.is_empty() {
                                            name_resp.on_hover_text(roots.join("\n"));
                                        }
                                        if *detected {
                                            Frame::none()
                                                .fill(p.safe_bg)
                                                .rounding(Rounding::same(3.0))
                                                .inner_margin(Margin::symmetric(5.0, 1.0))
                                                .show(ui, |ui| {
                                                    ui.label(RichText::new("감지됨").size(10.5).color(p.safe_fg));
                                                });
                                        } else {
                                            ui.label(RichText::new("미감지").size(11.0).color(p.text_muted));
                                        }
                                    });
                                    if let Some(r0) = roots.first() {
                                        ui.label(RichText::new(r0).size(11.0).color(p.text_muted));
                                    }
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if fluent_toggle(ui, &p, &mut enabled, true) {
                                        toggle_tool = Some((id.clone(), enabled));
                                    }
                                    ui.add_space(10.0);
                                    if cnt > 0 {
                                        if fluent_subtle_btn(ui, &p, "항목 보기").clicked() {
                                            jump_to_tool = Some(id.clone());
                                        }
                                        ui.label(
                                            RichText::new(format!("{cnt}개 · {}", human(bytes)))
                                                .size(12.5)
                                                .color(p.text),
                                        );
                                        let (brect, _) = ui.allocate_exact_size(Vec2::new(64.0, 5.0), Sense::hover());
                                        ui.painter().rect_filled(brect, Rounding::same(2.5), p.neutral_bg);
                                        let fill_w = ((bytes as f32 / max_tool_bytes as f32) * 64.0).max(3.0);
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(brect.min, Vec2::new(fill_w, 5.0)),
                                            Rounding::same(2.5),
                                            tool_color(id, p.is_dark),
                                        );
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });

        if let Some((id, enabled)) = toggle_tool {
            {
                let mut s = self.settings.lock().unwrap();
                s.set_tool_enabled(&id, enabled);
                s.save();
            }
            self.trigger_rescan();
        }
        if let Some(tid) = jump_to_tool {
            self.tool_filter = tid;
            self.quick_filter = QuickFilter::All;
            self.tab = Tab::Sessions;
            self.invalidate_cache();
        }
    }

    // ---- WinUI 3 ContentDialog: 프로그램 제거 ----
    fn draw_uninstall_confirm(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        draw_modal_backdrop(ctx, p.is_dark);

        let mut action = false;
        let mut cancel = false;

        egui::Window::new("uninstall_dialog")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .max_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .rounding(Rounding::same(8.0))
                    .shadow(ctx.style().visuals.window_shadow),
            )
            .show(ctx, |ui| {
                Frame::none().inner_margin(Margin::symmetric(22.0, 18.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("session-janitor를 제거할까요?").strong().size(16.5).color(p.text));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "• 시작 메뉴 바로가기와 프로그램 추가/제거 등록이 삭제됩니다.\n\
                             • 설정 파일과 사용자 세션 데이터(~/.claude 등)는 유지됩니다.\n\
                             • 제거 후 실행 중인 앱이 자동으로 종료됩니다.",
                        )
                        .size(12.5)
                        .color(p.text_muted),
                    );
                });
                Frame::none()
                    .fill(p.mica_bg)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding { nw: 0.0, ne: 0.0, sw: 8.0, se: 8.0 })
                    .inner_margin(Margin::symmetric(22.0, 14.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if fluent_btn_ex(ui, &p, "취소", FluentBtn::Standard, 32.0, 96.0, true, None).clicked() {
                                cancel = true;
                            }
                            if fluent_btn_ex(ui, &p, "제거", FluentBtn::Danger, 32.0, 96.0, true, None).clicked() {
                                action = true;
                            }
                        });
                    });
            });

        if action {
            self.uninstall_confirm = false;
            crate::installer::perform_uninstall();
        }
        if cancel {
            self.uninstall_confirm = false;
        }
    }
}

// ---------------------------------------------------------------------------
// 3. 설정 탭 (Windows 11 Settings 스타일 행 카드)
// ---------------------------------------------------------------------------

impl App {
    fn draw_settings(&mut self, ui: &mut Ui) {
        self.ensure_history_loaded();
        let p = self.palette;

        ui.label(RichText::new("설정").font(bold_font(20.0)).color(p.text));
        ui.add_space(10.0);

        let snap = self.settings.lock().unwrap().clone();
        let next_run = self.shared.lock().unwrap().next_run;
        let errors = self.shared.lock().unwrap().errors.clone();

        let mut new_cfg = snap.clone();
        let mut need_save = false;
        let mut need_rescan = false;
        let mut need_reconfig = false;
        let mut theme_changed = false;
        let mut autostart_toggled: Option<bool> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // ---- 모양 ----
            ui.label(RichText::new("모양").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "앱 테마",
                "Windows 시스템 라이트/다크 모드 및 강조색을 자동으로 따릅니다.",
                |ui| {
                    let opts = [
                        ("system".to_string(), "Windows 시스템 설정 사용".to_string()),
                        ("light".to_string(), "라이트".to_string()),
                        ("dark".to_string(), "다크".to_string()),
                    ];
                    if fluent_dropdown(ui, "theme_dropdown", &p, 196.0, &mut new_cfg.theme_mode, &opts) {
                        need_save = true;
                        theme_changed = true;
                    }
                },
            );

            ui.add_space(14.0);

            // ---- 스캔 일정 ----
            ui.label(RichText::new("스캔 기준 및 일정").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "미사용 기준 기간",
                "설정한 일수 동안 수정되지 않은 세션을 정리 대상으로 표시합니다.",
                |ui| {
                    if self.days_changed_hint && fluent_btn_compact(ui, &p, "적용 스캔").clicked() {
                        need_rescan = true;
                    }
                    if fluent_number_box(ui, &p, &mut new_cfg.days, 1, 365, " 일", 104.0) {
                        need_save = true;
                        self.days_changed_hint = true;
                    }
                    for preset in [90u32, 60, 30, 14, 7] {
                        let active = new_cfg.days == preset;
                        let kind = if active { FluentBtn::Accent } else { FluentBtn::Standard };
                        if fluent_btn_ex(ui, &p, &format!("{preset}일"), kind, 28.0, 0.0, true, None).clicked()
                            && new_cfg.days != preset
                        {
                            new_cfg.days = preset;
                            need_save = true;
                            need_rescan = true;
                        }
                    }
                },
            );
            ui.add_space(4.0);
            let next_str = next_run
                .map(|t| format!("다음 예정 스캔: {}", t.format("%Y-%m-%d %H:%M")))
                .unwrap_or_else(|| "매일 지정 시각에 자동으로 백그라운드 스캔을 실행합니다.".to_string());
            setting_card_row(ui, &p, "매일 자동 스캔 시각", &next_str, |ui| {
                if fluent_number_box(ui, &p, &mut new_cfg.hour, 0, 23, " 시", 104.0) {
                    need_save = true;
                    need_reconfig = true;
                }
            });

            ui.add_space(14.0);

            // ---- 삭제 및 안전 ----
            ui.label(RichText::new("삭제 및 안전").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "삭제 시 휴지통 사용",
                "영구 삭제 대신 Windows 휴지통으로 이동해 필요 시 복구할 수 있습니다.",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.use_trash, true) {
                        need_save = true;
                    }
                },
            );
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "캐시 정리 항목 포함",
                "대화 데이터는 제외하고 안전한 웹 캐시·로그(화이트리스트)만 표시합니다.",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.include_caches, true) {
                        need_save = true;
                        need_rescan = true;
                    }
                },
            );
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "GitHub 푸시 상태 검사",
                "로컬 .git 파일을 기준으로 미푸시 커밋과 변경 파일을 확인합니다 (네트워크 불필요).",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.git_check, true) {
                        need_save = true;
                        need_rescan = true;
                    }
                },
            );
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "Windows 시작 시 자동 실행",
                "로그인 시 창을 열지 않고 작업 표시줄 트레이에서 백그라운드로 실행합니다.",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.autostart, true) {
                        autostart_toggled = Some(new_cfg.autostart);
                    }
                },
            );

            ui.add_space(14.0);

            // ---- 자동 정리 및 알림 ----
            ui.label(RichText::new("자동 정리 및 알림").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "예약 스캔 후 안전한 항목 자동 정리",
                "보호 제외 · 캐시 제외 · 푸시 완료 및 변경 0건인 Git 저장소만 자동으로 정리합니다.",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.auto_clean, true) {
                        need_save = true;
                    }
                },
            );
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "자동 정리에 파일 세션(jsonl 등) 포함",
                "자동 정리가 켜져 있을 때 Git 저장소가 아닌 오래된 단일 대화 로그 파일도 포함합니다.",
                |ui| {
                    ui.add_enabled_ui(new_cfg.auto_clean, |ui| {
                        if fluent_toggle(ui, &p, &mut new_cfg.auto_clean_files, true) {
                            need_save = true;
                        }
                    });
                },
            );
            ui.add_space(4.0);
            setting_card_row(
                ui,
                &p,
                "예약 스캔 완료 알림",
                "매일 예약 스캔 또는 자동 정리가 끝나면 Windows 알림을 표시합니다.",
                |ui| {
                    if fluent_toggle(ui, &p, &mut new_cfg.scheduled_notify, true) {
                        need_save = true;
                    }
                },
            );

            ui.add_space(14.0);

            // ---- 정리 기록 ----
            ui.label(RichText::new("정리 기록").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            Frame::none()
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .rounding(Rounding::same(5.0))
                .inner_margin(Margin::symmetric(16.0, 11.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if self.history_cache.is_empty() {
                        ui.label(RichText::new("아직 정리 기록이 없습니다.").size(12.5).color(p.text_muted));
                    } else {
                        let total_bytes: u64 = self.history_cache.iter().map(|r| r.size).sum();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "누적 {}개 항목 · 약 {} 확보",
                                    self.history_cache.len(),
                                    human(total_bytes)
                                ))
                                .strong()
                                .size(13.5)
                                .color(p.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if fluent_btn_compact(ui, &p, "기록 파일 열기").clicked() {
                                    if let Some(hp) = crate::model::history_path() {
                                        let _ = std::process::Command::new("notepad").arg(hp).spawn();
                                    }
                                }
                                if fluent_btn_compact(ui, &p, "새로고침").clicked() {
                                    self.history_loaded = false;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        fluent_expander(ui, "history_expander", &p, "최근 기록 10건 보기", |ui| {
                            for r in self.history_cache.iter().rev().take(10) {
                                ui.label(
                                    RichText::new(format!(
                                        "{}  [{}] {} — {} ({})",
                                        r.ts,
                                        r.method,
                                        r.tool,
                                        r.label,
                                        human(r.size)
                                    ))
                                    .size(11.5)
                                    .color(p.text_muted),
                                );
                            }
                        });
                    }
                });

            ui.add_space(14.0);

            // ---- 사용자 지정 폴더 ----
            ui.label(RichText::new("사용자 지정 폴더").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            Frame::none()
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.border))
                .rounding(Rounding::same(5.0))
                .inner_margin(Margin::symmetric(16.0, 11.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("패턴이 비어 있으면 하위 항목 단위로, \"*.jsonl\" 같은 패턴이면 확장자 재귀 검색으로 수집합니다.")
                            .size(11.5)
                            .color(p.text_muted),
                    );
                    ui.add_space(6.0);
                    let mut remove_at: Option<usize> = None;
                    if !new_cfg.custom_sources.is_empty() {
                        egui::Grid::new("custom_grid").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label(RichText::new("사용").size(11.5).color(p.text_muted));
                            ui.label(RichText::new("이름").size(11.5).color(p.text_muted));
                            ui.label(RichText::new("폴더 경로").size(11.5).color(p.text_muted));
                            ui.label(RichText::new("패턴").size(11.5).color(p.text_muted));
                            ui.label("");
                            ui.end_row();

                            for (i, cs) in new_cfg.custom_sources.iter_mut().enumerate() {
                                if fluent_checkbox(ui, &p, &mut cs.enabled, None) {
                                    need_save = true;
                                    need_rescan = true;
                                }
                                if fluent_text_box(ui, &p, &mut cs.name, "이름", 110.0) {
                                    need_save = true;
                                }
                                if fluent_text_box(ui, &p, &mut cs.path, r"C:\경로\폴더", 310.0) {
                                    need_save = true;
                                }
                                if fluent_text_box(ui, &p, &mut cs.pattern, "*.jsonl", 86.0) {
                                    need_save = true;
                                }
                                if fluent_subtle_btn(ui, &p, "삭제").clicked() {
                                    remove_at = Some(i);
                                    need_save = true;
                                    need_rescan = true;
                                }
                                ui.end_row();
                            }
                        });
                        ui.add_space(6.0);
                    }
                    if let Some(i) = remove_at {
                        new_cfg.custom_sources.remove(i);
                    }
                    ui.horizontal(|ui| {
                        if fluent_btn(ui, &p, "폴더 추가").clicked() {
                            new_cfg.custom_sources.push(CustomSource {
                                name: String::new(),
                                path: String::new(),
                                pattern: String::new(),
                                enabled: true,
                            });
                            need_save = true;
                        }
                        if !new_cfg.custom_sources.is_empty() && fluent_btn(ui, &p, "변경 적용 스캔").clicked() {
                            need_rescan = true;
                        }
                    });
                });

            ui.add_space(14.0);

            // ---- 설치 관리 ----
            ui.label(RichText::new("앱 설치 관리").strong().size(13.5).color(p.text));
            ui.add_space(4.0);
            let installed = crate::installer::is_installed();
            let install_desc = if installed {
                crate::installer::installed_exe()
                    .map(|ep| format!("설치됨 — {}", ep.display()))
                    .unwrap_or_else(|| "설치됨".to_string())
            } else {
                "미설치 상태입니다 (휴대용 모드로 실행 중).".to_string()
            };
            setting_card_row(ui, &p, "session-janitor 설치", &install_desc, |ui| {
                if fluent_btn(ui, &p, "프로그램 제거…").clicked() {
                    self.uninstall_confirm = true;
                }
                if fluent_accent_button(ui, &p, "시작 메뉴에 설치", !installed).clicked() {
                    match crate::installer::install() {
                        Ok(msg) => {
                            let path = msg.lines().last().unwrap_or("").to_string();
                            self.status = format!("설치 완료 — 시작 메뉴에서 실행할 수 있습니다 ({path})");
                            self.status_is_error = false;
                        }
                        Err(e) => {
                            self.status = e;
                            self.status_is_error = true;
                        }
                    }
                }
            });

            // ---- 오류 로그 ----
            if !errors.is_empty() {
                ui.add_space(14.0);
                ui.label(
                    RichText::new(format!("오류 로그 ({})", errors.len()))
                        .strong()
                        .size(13.5)
                        .color(p.danger_fg),
                );
                ui.add_space(4.0);
                Frame::none()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .rounding(Rounding::same(5.0))
                    .inner_margin(Margin::symmetric(16.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for e in errors.iter().take(20) {
                            ui.label(RichText::new(e).size(11.5).color(p.danger_fg));
                        }
                        ui.add_space(6.0);
                        if fluent_btn_compact(ui, &p, "오류 목록 지우기").clicked() {
                            self.shared.lock().unwrap().errors.clear();
                        }
                    });
            }
            ui.add_space(10.0);
        });

        // 변경 사항 저장/반영
        if let Some(auto) = autostart_toggled {
            match autostart::set(auto) {
                Ok(()) => {
                    need_save = true;
                    self.status = if auto {
                        "Windows 시작 프로그램에 등록했습니다.".into()
                    } else {
                        "시작 프로그램 등록을 해제했습니다.".into()
                    };
                    self.status_is_error = false;
                }
                Err(e) => {
                    new_cfg.autostart = !auto;
                    self.status = e;
                    self.status_is_error = true;
                }
            }
        }
        if need_save {
            let mut s = self.settings.lock().unwrap();
            *s = new_cfg;
            s.save();
        }
        if theme_changed {
            let ctx = ui.ctx().clone();
            self.sync_theme_if_needed(&ctx, true);
        }
        if need_reconfig {
            let _ = self.cmd_tx.send(Cmd::Reconfigure);
        }
        if need_rescan {
            self.trigger_rescan();
        }
    }
}

/// Windows 11 네이티브 폰트 조합:
/// 비례 폰트: Segoe UI(영문/숫자) → 맑은 고딕(한글)
/// 볼드 폰트: Segoe UI Bold → 맑은 고딕 Bold
/// 고정폭 폰트: Consolas → 맑은 고딕
fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();

    let mut prop_added: Vec<String> = Vec::new();
    for (name, path) in [
        ("win-segoe-ui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("win-malgun", r"C:\Windows\Fonts\malgun.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data.insert(name.to_string(), egui::FontData::from_owned(bytes));
            prop_added.push(name.to_string());
        }
    }
    if prop_added.is_empty() {
        if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\gulim.ttc") {
            defs.font_data.insert("win-gulim".to_string(), egui::FontData::from_owned(bytes));
            prop_added.push("win-gulim".to_string());
        }
    }
    if !prop_added.is_empty() {
        let prop = defs.families.entry(egui::FontFamily::Proportional).or_default();
        for name in prop_added.iter().rev() {
            prop.insert(0, name.clone());
        }
    }

    // 실제 Bold 폰트 패밀리 (egui의 strong()은 색만 바꾸므로 진짜 굵은 글꼴 별도 등록)
    let mut bold_added: Vec<String> = Vec::new();
    for (name, path) in [
        ("win-segoe-ui-bold", r"C:\Windows\Fonts\segoeuib.ttf"),
        ("win-malgun-bold", r"C:\Windows\Fonts\malgunbd.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data.insert(name.to_string(), egui::FontData::from_owned(bytes));
            bold_added.push(name.to_string());
        }
    }
    if bold_added.is_empty() {
        bold_added = prop_added.clone();
    } else {
        for fallback in &prop_added {
            if !bold_added.contains(fallback) {
                bold_added.push(fallback.clone());
            }
        }
    }
    defs.families
        .insert(egui::FontFamily::Name("bold".into()), bold_added);

    let mut mono_added: Vec<String> = Vec::new();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        defs.font_data.insert("win-consolas".to_string(), egui::FontData::from_owned(bytes));
        mono_added.push("win-consolas".to_string());
    }
    if defs.font_data.contains_key("win-malgun") {
        mono_added.push("win-malgun".to_string());
    }
    if !mono_added.is_empty() {
        let mono = defs.families.entry(egui::FontFamily::Monospace).or_default();
        for name in mono_added.iter().rev() {
            mono.insert(0, name.clone());
        }
    }

    ctx.set_fonts(defs);
}
