//! Modern dark-mode native Win32 Settings UI (DeskLand / Argus style).
//!
//! Pure double-buffered GDI + Windows 11 DWM immersive dark chrome:
//! - Zero external UI frameworks, zero WebView2/Electron bloat, 0% idle CPU.
//! - Rounded dark surface cards, glowing cyan segmented pills, custom draggable
//!   sliders, pill toggle switches, and click-to-capture global hotkey keycaps.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use tracing::warn;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect,
    GetStockObject, InvalidateRect, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, FW_SEMIBOLD,
    HBRUSH, HDC, HFONT, HPEN, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetWindowLongPtrW, IsWindow, LoadCursorW, PostMessageW, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW, GWLP_USERDATA, IDC_ARROW,
    IDC_HAND, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT, WM_SETCURSOR,
    WM_SYSKEYDOWN, WNDCLASSEXW, WS_CAPTION, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
};

use crate::display::{format_monitor_selection, is_monitor_selected, MonitorInfo};
use crate::platform::windows::{show_help_about_dialog, to_wide, APP_VERSION};
use crate::settings::{
    normalize_hotkey, AnimationMode, CharacterGroup, CharacterKind, Language, ParticleDensity,
    Settings,
};
use crate::window::WM_APP_SETTINGS_CHANGED;

const SETTINGS_CLASS_NAME: &str = "HoloWhaleModernSettings";
const WM_MOUSELEAVE: u32 = 0x02A3;
const WIN_W: i32 = 504;
const WIN_H: i32 = 704;
const MAX_UI_MONITORS: usize = 6;

// --- Modern Obsidian + Bioluminescent Cyan Palette (Win32 COLORREF = 0x00BBGGRR) ---
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

const COL_BG: COLORREF = rgb(11, 16, 25);           // #0B1019 deep midnight canvas
const COL_CARD: COLORREF = rgb(19, 27, 42);         // #131B2A dark slate card
const COL_CARD_BORDER: COLORREF = rgb(34, 51, 77);  // #22334D crisp 1px card outline
const COL_PILL: COLORREF = rgb(25, 36, 56);         // #192438 unselected pill
const COL_PILL_HOVER: COLORREF = rgb(34, 49, 74);   // #22314A hover pill
const COL_ACCENT: COLORREF = rgb(14, 185, 230);     // #0EB9E6 glowing cyan primary
const COL_ACCENT_SOFT: COLORREF = rgb(14, 58, 82);  // #0E3A52 subtle active cyan fill
const COL_ACCENT_HI: COLORREF = rgb(56, 224, 255);  // #38E0FF bright cyan highlight
const COL_EMERALD: COLORREF = rgb(34, 211, 154);    // #22D39A saved / live badge
const COL_TEXT: COLORREF = rgb(236, 245, 255);      // #ECF5FF primary crisp white
const COL_TEXT_DIM: COLORREF = rgb(138, 162, 192);  // #8AA2C0 muted label
const COL_TRACK: COLORREF = rgb(36, 50, 74);        // #24324A slider/switch track
const COL_WHITE: COLORREF = rgb(248, 252, 255);

const COL_POPUP_BG: COLORREF = rgb(14, 21, 34);     // #0E1522 elevated dropdown surface

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenDdl {
    Group,
    Character,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitId {
    LangEn,
    LangVi,
    QuickChar(CharacterKind),
    DdlGroup,
    DdlChar,
    DdlPickGroup(CharacterGroup),
    DdlPickChar(CharacterKind),
    ModeA,
    ModeB,
    MonAll,
    MonIdx(usize),
    SliderSpeed,
    SliderScale,
    SliderGlow,
    DensityLow,
    DensityMed,
    DensityHigh,
    Fps30,
    Fps60,
    ToggleTop,
    ToggleClick,
    ToggleStartup,
    ToggleFullscreen,
    HotkeyHide,
    HotkeyWhale,
    HotkeyNaut,
    HotkeyAmumu,
    BtnHelp,
    BtnReset,
    BtnApply,
    BtnClose,
}

#[derive(Clone, Copy)]
struct HitRect {
    id: HitId,
    rc: RECT,
}

struct SettingsDialogState {
    owner_hwnd: HWND,
    shared: Arc<Mutex<Settings>>,
    draft: Settings,
    active_group: CharacterGroup,
    monitors: Vec<MonitorInfo>,
    hits: Vec<HitRect>,
    ddl_hits: Vec<HitRect>,
    open_ddl: Option<OpenDdl>,
    hover: Option<HitId>,
    dragging: Option<HitId>,
    capturing_hk: Option<HitId>,
    saved_flash: bool,
    tracking_mouse: bool,
    font_title: HFONT,
    font_section: HFONT,
    font_body: HFONT,
    font_small: HFONT,
}

impl Drop for SettingsDialogState {
    fn drop(&mut self) {
        unsafe {
            for f in [self.font_title, self.font_section, self.font_body, self.font_small] {
                if !f.0.is_null() {
                    let _ = DeleteObject(f);
                }
            }
        }
    }
}

pub struct SettingsWindow {
    hwnd: Option<HWND>,
    shared: Arc<Mutex<Settings>>,
}

impl SettingsWindow {
    pub fn new(initial: Settings) -> Self {
        Self {
            hwnd: None,
            shared: Arc::new(Mutex::new(initial)),
        }
    }

    pub fn hwnd(&self) -> Option<HWND> {
        self.hwnd
    }

    pub fn latest_settings(&self) -> Settings {
        self.shared.lock().unwrap().clone()
    }

    pub fn sync_external(&self, settings: &Settings) {
        *self.shared.lock().unwrap() = settings.clone();
    }

    pub fn open(&mut self, owner_hwnd: HWND, current: &Settings, monitors: &[MonitorInfo]) {
        *self.shared.lock().unwrap() = current.clone();

        if let Some(hwnd) = self.hwnd {
            unsafe {
                if IsWindow(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = InvalidateRect(hwnd, None, false);
                    return;
                }
            }
            self.hwnd = None;
        }

        unsafe {
            let hmodule = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    warn!("GetModuleHandleW failed for settings window: {e}");
                    return;
                }
            };
            let hinstance = HINSTANCE(hmodule.0);
            let class_name = to_wide(SETTINGS_CLASS_NAME);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinstance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH::default(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
            let mut wr = RECT {
                left: 0,
                top: 0,
                right: WIN_W,
                bottom: WIN_H,
            };
            let _ = AdjustWindowRectEx(&mut wr, style, false, Default::default());

            let ui_monitors: Vec<MonitorInfo> =
                monitors.iter().take(MAX_UI_MONITORS).cloned().collect();

            let state = Box::new(SettingsDialogState {
                owner_hwnd,
                shared: Arc::clone(&self.shared),
                draft: current.clone(),
                active_group: current.character.group(),
                monitors: ui_monitors,
                hits: Vec::with_capacity(36),
                ddl_hits: Vec::with_capacity(8),
                open_ddl: None,
                hover: None,
                dragging: None,
                capturing_hk: None,
                saved_flash: false,
                tracking_mouse: false,
                font_title: make_font("Segoe UI", 19, FW_BOLD.0 as i32),
                font_section: make_font("Segoe UI", 11, FW_BOLD.0 as i32),
                font_body: make_font("Segoe UI", 13, FW_SEMIBOLD.0 as i32),
                font_small: make_font("Segoe UI", 12, FW_NORMAL.0 as i32),
            });
            let state_ptr = Box::into_raw(state) as *const c_void;

            let title = to_wide(&format!("HoloWhale Desktop v{APP_VERSION} — Settings"));
            match CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                140,
                40,
                wr.right - wr.left,
                wr.bottom - wr.top,
                None,
                None,
                hinstance,
                Some(state_ptr),
            ) {
                Ok(hwnd) => {
                    apply_dwm_dark_chrome(hwnd);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    self.hwnd = Some(hwnd);
                }
                Err(e) => {
                    let _ = Box::from_raw(state_ptr as *mut SettingsDialogState);
                    warn!("Failed to create modern settings window: {e}");
                }
            }
        }
    }
}

unsafe fn apply_dwm_dark_chrome(hwnd: HWND) {
    let dark: i32 = 1;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const i32 as *const c_void,
        std::mem::size_of::<i32>() as u32,
    );
    let cap: u32 = COL_BG.0;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_CAPTION_COLOR,
        &cap as *const u32 as *const c_void,
        std::mem::size_of::<u32>() as u32,
    );
    let border: u32 = COL_CARD_BORDER.0;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR,
        &border as *const u32 as *const c_void,
        std::mem::size_of::<u32>() as u32,
    );
}

unsafe fn make_font(face: &str, px: i32, weight: i32) -> HFONT {
    let w = to_wide(face);
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        0,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(w.as_ptr()),
    )
}

unsafe fn fill_round_rect(hdc: HDC, rc: RECT, r: i32, fill: COLORREF, border: Option<COLORREF>) {
    let brush = CreateSolidBrush(fill);
    let pen: HPEN = match border {
        Some(c) => CreatePen(PS_SOLID, 1, c),
        None => HPEN(GetStockObject(NULL_PEN).0),
    };
    let old_b = SelectObject(hdc, brush);
    let old_p = SelectObject(hdc, pen);
    let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, r, r);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    let _ = DeleteObject(brush);
    if border.is_some() {
        let _ = DeleteObject(pen);
    }
}

unsafe fn draw_text(hdc: HDC, text: &str, mut rc: RECT, font: HFONT, col: COLORREF, flags: u32) {
    let old_f = SelectObject(hdc, font);
    SetTextColor(hdc, col);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(
        hdc,
        &mut wide,
        &mut rc,
        windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT(
            flags | DT_SINGLELINE.0 | DT_VCENTER.0 | DT_NOPREFIX.0,
        ),
    );
    SelectObject(hdc, old_f);
}

fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}

fn pt_in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

unsafe fn paint_modern_ui(hwnd: HWND, st: &mut SettingsDialogState) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut cr = RECT::default();
    let _ = GetClientRect(hwnd, &mut cr);
    let cw = (cr.right - cr.left).max(1);
    let ch = (cr.bottom - cr.top).max(1);

    // Double-buffered offscreen bitmap for 100% flicker-free rendering
    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
    let old_bmp = SelectObject(mem_dc, mem_bmp);
    SetBkMode(mem_dc, TRANSPARENT);

    let bg_brush = CreateSolidBrush(COL_BG);
    FillRect(mem_dc, &cr, bg_brush);
    let _ = DeleteObject(bg_brush);

    st.hits.clear();
    st.ddl_hits.clear();
    let lang = st.draft.language;

    // --- HEADER BAR ---
    // Glowing cyan emblem dot
    let dot_b = CreateSolidBrush(COL_ACCENT);
    let dot_p = CreatePen(PS_SOLID, 1, COL_ACCENT_HI);
    let ob = SelectObject(mem_dc, dot_b);
    let op = SelectObject(mem_dc, dot_p);
    let _ = Ellipse(mem_dc, 18, 18, 34, 34);
    SelectObject(mem_dc, ob);
    SelectObject(mem_dc, op);
    let _ = DeleteObject(dot_b);
    let _ = DeleteObject(dot_p);

    draw_text(mem_dc, "HoloWhale Desktop", rect(42, 10, 224, 36), st.font_title, COL_TEXT, DT_LEFT.0);
    // Version pill
    let v_rc = rect(226, 15, 282, 35);
    fill_round_rect(mem_dc, v_rc, 10, COL_ACCENT_SOFT, Some(COL_ACCENT));
    draw_text(mem_dc, &format!("v{APP_VERSION}"), v_rc, st.font_section, COL_ACCENT_HI, DT_CENTER.0);
    draw_text(
        mem_dc,
        lang.tr(
            "Native Rust · DirectX 12 Transparent Overlay",
            "Native Rust · Lớp phủ DirectX 12 trong suốt",
        ),
        rect(42, 34, 304, 50),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );

    // Compact EN / VI language switcher pills
    let lang_en_rc = rect(cw - 196, 14, cw - 165, 42);
    draw_pill_btn(mem_dc, lang_en_rc, "EN", lang == Language::En, st.hover == Some(HitId::LangEn), st.font_section);
    st.hits.push(HitRect { id: HitId::LangEn, rc: lang_en_rc });

    let lang_vi_rc = rect(cw - 161, 14, cw - 130, 42);
    draw_pill_btn(mem_dc, lang_vi_rc, "VI", lang == Language::Vi, st.hover == Some(HitId::LangVi), st.font_section);
    st.hits.push(HitRect { id: HitId::LangVi, rc: lang_vi_rc });

    // Header GitHub / Guide pill button
    let help_rc = rect(cw - 122, 14, cw - 16, 42);
    let help_hov = st.hover == Some(HitId::BtnHelp);
    fill_round_rect(
        mem_dc,
        help_rc,
        14,
        if help_hov { COL_ACCENT_SOFT } else { COL_CARD },
        Some(if help_hov { COL_ACCENT_HI } else { COL_CARD_BORDER }),
    );
    draw_text(
        mem_dc,
        lang.tr("Guide / GitHub", "Hướng dẫn"),
        help_rc,
        st.font_small,
        COL_ACCENT_HI,
        DT_CENTER.0,
    );
    st.hits.push(HitRect { id: HitId::BtnHelp, rc: help_rc });

    let px = 16;
    let pw = cw - 32;

    // --- CARD 1: CHARACTERS & DISPLAY ---
    let c1 = rect(px, 58, px + pw, 244);
    fill_round_rect(mem_dc, c1, 14, COL_CARD, Some(COL_CARD_BORDER));
    draw_text(
        mem_dc,
        lang.tr("CHARACTERS & DISPLAY", "NHÂN VẬT & HIỂN THỊ"),
        rect(c1.left + 14, c1.top + 8, c1.right - 14, c1.top + 26),
        st.font_section,
        COL_ACCENT_HI,
        DT_LEFT.0,
    );

    // Row 1: Featured best-choice quick picks (Whale, Chuồn Chuồn, Nautilus) always visible on screen
    let feat_y = c1.top + 30;
    draw_text(
        mem_dc,
        lang.tr("Featured", "Nổi bật"),
        rect(c1.left + 14, feat_y, c1.left + 84, feat_y + 30),
        st.font_small,
        COL_ACCENT_HI,
        DT_LEFT.0,
    );
    let feat_x0 = c1.left + 88;
    let feat_w = (c1.right - 14 - feat_x0 - 16) / 3;
    let featured = [
        CharacterKind::Whale,
        CharacterKind::Dragonfly,
        CharacterKind::Nautilus,
    ];
    for (idx, &kind) in featured.iter().enumerate() {
        let id = HitId::QuickChar(kind);
        let x0 = feat_x0 + idx as i32 * (feat_w + 8);
        let rc = rect(x0, feat_y, x0 + feat_w, feat_y + 30);
        draw_pill_btn(
            mem_dc,
            rc,
            kind.short_label(lang),
            st.draft.character == kind,
            st.hover == Some(id),
            st.font_body,
        );
        st.hits.push(HitRect { id, rc });
    }

    // Row 2: Scalable Group DDL + Character DDL (lists ALL groups & characters including featured ones)
    let ddl_y = feat_y + 38;
    draw_text(
        mem_dc,
        lang.tr("Group", "Nhóm"),
        rect(c1.left + 14, ddl_y, c1.left + 60, ddl_y + 30),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );
    let grp_ddl_rc = rect(c1.left + 62, ddl_y, c1.left + 214, ddl_y + 30);
    let grp_count = CharacterKind::in_group(st.active_group).len();
    let grp_text = format!("{} ({})", st.active_group.label(lang), grp_count);
    draw_ddl_box(
        mem_dc,
        grp_ddl_rc,
        &grp_text,
        st.open_ddl == Some(OpenDdl::Group),
        st.hover == Some(HitId::DdlGroup),
        st.font_small,
    );
    st.hits.push(HitRect { id: HitId::DdlGroup, rc: grp_ddl_rc });

    draw_text(
        mem_dc,
        lang.tr("Character", "Nhân vật"),
        rect(c1.left + 224, ddl_y, c1.left + 290, ddl_y + 30),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );
    let char_ddl_rc = rect(c1.left + 292, ddl_y, c1.right - 14, ddl_y + 30);
    draw_ddl_box(
        mem_dc,
        char_ddl_rc,
        st.draft.character.label(lang),
        st.open_ddl == Some(OpenDdl::Character),
        st.hover == Some(HitId::DdlChar),
        st.font_small,
    );
    st.hits.push(HitRect { id: HitId::DdlChar, rc: char_ddl_rc });

    // Row 3: Whale Mode row
    let mode_y = ddl_y + 38;
    draw_text(
        mem_dc,
        lang.tr("Whale Mode", "Chế độ Cá Voi"),
        rect(c1.left + 14, mode_y, c1.left + 106, mode_y + 28),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );
    let m_w = (pw - 124 - 8) / 2;
    for (idx, (id, label, active)) in [
        (
            HitId::ModeA,
            lang.tr("Mode A · 2D Side-View", "Chế độ A · 2D Ngang"),
            st.draft.animation_mode == AnimationMode::ModeA,
        ),
        (
            HitId::ModeB,
            lang.tr("Mode B · 3D Swimming", "Chế độ B · Bơi 3D"),
            st.draft.animation_mode == AnimationMode::ModeB,
        ),
    ]
    .iter()
    .enumerate()
    {
        let x0 = c1.left + 110 + idx as i32 * (m_w + 8);
        let rc = rect(x0, mode_y, x0 + m_w, mode_y + 28);
        draw_pill_btn(mem_dc, rc, label, *active, st.hover == Some(*id), st.font_small);
        st.hits.push(HitRect { id: *id, rc });
    }

    // Row 4: Monitors chip row
    let mon_y = mode_y + 36;
    draw_text(
        mem_dc,
        lang.tr("Monitors", "Màn hình"),
        rect(c1.left + 14, mon_y, c1.left + 106, mon_y + 28),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );
    let is_all = st.draft.monitor_selection.eq_ignore_ascii_case("All");
    let mut mx = c1.left + 110;
    let all_rc = rect(mx, mon_y, mx + 54, mon_y + 28);
    draw_pill_btn(mem_dc, all_rc, lang.tr("All", "Tất cả"), is_all, st.hover == Some(HitId::MonAll), st.font_small);
    st.hits.push(HitRect { id: HitId::MonAll, rc: all_rc });
    mx += 62;
    for (i, _m) in st.monitors.iter().take(MAX_UI_MONITORS).enumerate() {
        let active = is_monitor_selected(&st.monitors, i, &st.draft.monitor_selection);
        let id = HitId::MonIdx(i);
        let chip = rect(mx, mon_y, mx + 50, mon_y + 28);
        draw_pill_btn(mem_dc, chip, &format!("M{}", i + 1), active, st.hover == Some(id), st.font_small);
        st.hits.push(HitRect { id, rc: chip });
        mx += 56;
    }

    // --- CARD 2: VISUALS & PERFORMANCE ---
    let c2 = rect(px, 254, px + pw, 416);
    fill_round_rect(mem_dc, c2, 14, COL_CARD, Some(COL_CARD_BORDER));
    draw_text(
        mem_dc,
        lang.tr("VISUALS & PERFORMANCE", "HIỂN THỊ & HIỆU NĂNG"),
        rect(c2.left + 14, c2.top + 8, c2.right - 14, c2.top + 26),
        st.font_section,
        COL_ACCENT_HI,
        DT_LEFT.0,
    );

    let sl_x0 = c2.left + 92;
    let sl_x1 = c2.right - 68;
    for (idx, (id, label, val_str, norm)) in [
        (
            HitId::SliderSpeed,
            lang.tr("Speed", "Tốc độ"),
            format!("{}/10", st.draft.animation_speed),
            (st.draft.animation_speed.saturating_sub(1) as f32) / 9.0,
        ),
        (
            HitId::SliderScale,
            lang.tr("Scale", "Kích thước"),
            format!("{}%", st.draft.whale_scale),
            (st.draft.whale_scale.saturating_sub(30) as f32) / 120.0,
        ),
        (
            HitId::SliderGlow,
            lang.tr("Glow", "Độ sáng"),
            format!("{}%", st.draft.glow_intensity),
            (st.draft.glow_intensity as f32) / 100.0,
        ),
    ]
    .iter()
    .enumerate()
    {
        let sy = c2.top + 32 + idx as i32 * 30;
        draw_text(mem_dc, label, rect(c2.left + 14, sy, sl_x0 - 6, sy + 24), st.font_small, COL_TEXT_DIM, DT_LEFT.0);
        let track_rc = rect(sl_x0, sy, sl_x1, sy + 24);
        draw_slider(mem_dc, track_rc, *norm, st.hover == Some(*id) || st.dragging == Some(*id));
        draw_text(mem_dc, val_str, rect(sl_x1 + 8, sy, c2.right - 12, sy + 24), st.font_body, COL_TEXT, DT_RIGHT.0);
        st.hits.push(HitRect { id: *id, rc: track_rc });
    }

    // Particles + FPS bottom row inside Card 2
    let pf_y = c2.top + 124;
    draw_text(
        mem_dc,
        lang.tr("Particles", "Hạt sáng"),
        rect(c2.left + 14, pf_y, c2.left + 84, pf_y + 28),
        st.font_small,
        COL_TEXT_DIM,
        DT_LEFT.0,
    );
    for (idx, (id, lbl, active)) in [
        (HitId::DensityLow, lang.tr("Low", "Thấp"), st.draft.particle_density == ParticleDensity::Low),
        (HitId::DensityMed, lang.tr("Med", "Vừa"), st.draft.particle_density == ParticleDensity::Medium),
        (HitId::DensityHigh, lang.tr("High", "Cao"), st.draft.particle_density == ParticleDensity::High),
    ]
    .iter()
    .enumerate()
    {
        let x0 = c2.left + 88 + idx as i32 * 64;
        let rc = rect(x0, pf_y, x0 + 58, pf_y + 28);
        draw_pill_btn(mem_dc, rc, lbl, *active, st.hover == Some(*id), st.font_small);
        st.hits.push(HitRect { id: *id, rc });
    }
    draw_text(mem_dc, "FPS", rect(c2.left + 298, pf_y, c2.left + 332, pf_y + 28), st.font_small, COL_TEXT_DIM, DT_LEFT.0);
    for (idx, (id, lbl, active)) in [
        (HitId::Fps30, "30", st.draft.frame_rate < 45),
        (HitId::Fps60, "60", st.draft.frame_rate >= 45),
    ]
    .iter()
    .enumerate()
    {
        let x0 = c2.left + 336 + idx as i32 * 64;
        let rc = rect(x0, pf_y, x0 + 58, pf_y + 28);
        draw_pill_btn(mem_dc, rc, lbl, *active, st.hover == Some(*id), st.font_small);
        st.hits.push(HitRect { id: *id, rc });
    }

    // --- CARD 3: BEHAVIOR (2x2 Modern Toggle Switches) ---
    let c3 = rect(px, 426, px + pw, 520);
    fill_round_rect(mem_dc, c3, 14, COL_CARD, Some(COL_CARD_BORDER));
    draw_text(
        mem_dc,
        lang.tr("BEHAVIOR", "HÀNH VI"),
        rect(c3.left + 14, c3.top + 8, c3.right - 14, c3.top + 26),
        st.font_section,
        COL_ACCENT_HI,
        DT_LEFT.0,
    );

    let col_w = (pw - 28 - 16) / 2;
    for (idx, (id, label, on)) in [
        (HitId::ToggleTop, lang.tr("Always on Top", "Luôn ở trên cùng"), st.draft.always_on_top),
        (HitId::ToggleClick, lang.tr("Click-Through", "Xuyên click chuột"), st.draft.click_through),
        (HitId::ToggleStartup, lang.tr("Start with Windows", "Chạy cùng Windows"), st.draft.start_with_windows),
        (HitId::ToggleFullscreen, lang.tr("Pause on Fullscreen", "Dừng khi toàn màn hình"), st.draft.pause_on_fullscreen),
    ]
    .iter()
    .enumerate()
    {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let x0 = c3.left + 14 + col * (col_w + 16);
        let y0 = c3.top + 30 + row * 30;
        let row_rc = rect(x0, y0, x0 + col_w, y0 + 26);
        draw_text(mem_dc, label, rect(x0, y0, x0 + col_w - 46, y0 + 26), st.font_small, COL_TEXT, DT_LEFT.0);
        draw_toggle(mem_dc, x0 + col_w - 40, y0 + 3, *on, st.hover == Some(*id));
        st.hits.push(HitRect { id: *id, rc: row_rc });
    }

    // --- CARD 4: GLOBAL HOTKEYS (Click-to-Capture Keycaps) ---
    let c4 = rect(px, 530, px + pw, 636);
    fill_round_rect(mem_dc, c4, 14, COL_CARD, Some(COL_CARD_BORDER));
    draw_text(
        mem_dc,
        lang.tr(
            "GLOBAL HOTKEYS  (CLICK KEYCAP TO REBIND · BACKSPACE TO DISABLE)",
            "PHÍM TẮT TOÀN CỤC  (NHẤN Ô PHÍM ĐỂ ĐỔI · BACKSPACE ĐỂ TẮT)",
        ),
        rect(c4.left + 14, c4.top + 8, c4.right - 14, c4.top + 26),
        st.font_section,
        COL_ACCENT_HI,
        DT_LEFT.0,
    );

    for (idx, (id, label, val)) in [
        (HitId::HotkeyHide, lang.tr("Hide / Show", "Ẩn / Hiện"), st.draft.hotkey_toggle_hide.as_str()),
        (HitId::HotkeyWhale, lang.tr("Whale (1)", "Cá Voi (1)"), st.draft.hotkey_char_whale.as_str()),
        (HitId::HotkeyNaut, "Nautilus (2)", st.draft.hotkey_char_nautilus.as_str()),
        (HitId::HotkeyAmumu, "Amumu (3)", st.draft.hotkey_char_amumu.as_str()),
    ]
    .iter()
    .enumerate()
    {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let x0 = c4.left + 14 + col * (col_w + 16);
        let y0 = c4.top + 32 + row * 34;
        draw_text(mem_dc, label, rect(x0, y0, x0 + 82, y0 + 28), st.font_small, COL_TEXT_DIM, DT_LEFT.0);
        let cap_rc = rect(x0 + 84, y0, x0 + col_w, y0 + 28);
        let is_cap = st.capturing_hk == Some(*id);
        let txt = if is_cap {
            lang.tr("Press keys...", "Nhấn phím...")
        } else if val.is_empty() {
            lang.tr("Disabled", "Đã tắt")
        } else {
            val
        };
        draw_pill_btn(mem_dc, cap_rc, txt, is_cap, st.hover == Some(*id), st.font_small);
        st.hits.push(HitRect { id: *id, rc: cap_rc });
    }

    // --- FOOTER ACTION BAR ---
    let fy = 650;
    let reset_rc = rect(px, fy, px + 118, fy + 38);
    draw_pill_btn(
        mem_dc,
        reset_rc,
        lang.tr("Reset Defaults", "Khôi phục gốc"),
        false,
        st.hover == Some(HitId::BtnReset),
        st.font_small,
    );
    st.hits.push(HitRect { id: HitId::BtnReset, rc: reset_rc });

    if st.saved_flash {
        draw_text(
            mem_dc,
            lang.tr("Saved", "Đã lưu"),
            rect(px + 128, fy, px + 230, fy + 38),
            st.font_body,
            COL_EMERALD,
            DT_LEFT.0,
        );
    }

    let close_rc = rect(cw - 16 - 86, fy, cw - 16, fy + 38);
    draw_pill_btn(
        mem_dc,
        close_rc,
        lang.tr("Close", "Đóng"),
        false,
        st.hover == Some(HitId::BtnClose),
        st.font_small,
    );
    st.hits.push(HitRect { id: HitId::BtnClose, rc: close_rc });

    let apply_rc = rect(close_rc.left - 134, fy, close_rc.left - 10, fy + 38);
    let apply_hov = st.hover == Some(HitId::BtnApply);
    fill_round_rect(
        mem_dc,
        apply_rc,
        16,
        if apply_hov { COL_ACCENT_HI } else { COL_ACCENT },
        Some(COL_ACCENT_HI),
    );
    draw_text(
        mem_dc,
        lang.tr("Apply & Save", "Áp dụng & Lưu"),
        apply_rc,
        st.font_body,
        COL_BG,
        DT_CENTER.0,
    );
    st.hits.push(HitRect { id: HitId::BtnApply, rc: apply_rc });

    // --- FLOATING DROPDOWN POPUP (rendered last so it sits above all cards) ---
    if let Some(open) = st.open_ddl {
        let item_h = 30;
        let pad = 6;
        match open {
            OpenDdl::Group => {
                let items = CharacterGroup::ALL;
                let pop_w = (grp_ddl_rc.right - grp_ddl_rc.left).max(176);
                let pop_h = items.len() as i32 * item_h + pad * 2;
                let pop_rc = rect(grp_ddl_rc.left, grp_ddl_rc.bottom + 4, grp_ddl_rc.left + pop_w, grp_ddl_rc.bottom + 4 + pop_h);
                fill_round_rect(mem_dc, pop_rc, 12, COL_POPUP_BG, Some(COL_ACCENT));
                for (i, &grp) in items.iter().enumerate() {
                    let id = HitId::DdlPickGroup(grp);
                    let iy = pop_rc.top + pad + i as i32 * item_h;
                    let irc = rect(pop_rc.left + 5, iy, pop_rc.right - 5, iy + item_h - 2);
                    let active = st.active_group == grp;
                    let hovered = st.hover == Some(id);
                    let lbl = format!("{} ({})", grp.label(lang), CharacterKind::in_group(grp).len());
                    draw_ddl_item(mem_dc, irc, &lbl, active, hovered, st.font_small);
                    st.ddl_hits.push(HitRect { id, rc: irc });
                }
            }
            OpenDdl::Character => {
                let items = CharacterKind::in_group(st.active_group);
                let pop_w = (char_ddl_rc.right - char_ddl_rc.left).max(210);
                let pop_r = c1.right - 14;
                let pop_l = pop_r - pop_w;
                let pop_h = items.len() as i32 * item_h + pad * 2;
                let pop_rc = rect(pop_l, char_ddl_rc.bottom + 4, pop_r, char_ddl_rc.bottom + 4 + pop_h);
                fill_round_rect(mem_dc, pop_rc, 12, COL_POPUP_BG, Some(COL_ACCENT));
                for (i, &kind) in items.iter().enumerate() {
                    let id = HitId::DdlPickChar(kind);
                    let iy = pop_rc.top + pad + i as i32 * item_h;
                    let irc = rect(pop_rc.left + 5, iy, pop_rc.right - 5, iy + item_h - 2);
                    let active = st.draft.character == kind;
                    let hovered = st.hover == Some(id);
                    draw_ddl_item(mem_dc, irc, kind.label(lang), active, hovered, st.font_small);
                    st.ddl_hits.push(HitRect { id, rc: irc });
                }
            }
        }
    }

    let _ = BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(mem_bmp);
    let _ = DeleteDC(mem_dc);
    let _ = EndPaint(hwnd, &ps);
}

unsafe fn draw_ddl_box(hdc: HDC, rc: RECT, label: &str, open: bool, hovered: bool, font: HFONT) {
    let (fill, border, text_col) = if open {
        (COL_ACCENT_SOFT, COL_ACCENT_HI, COL_WHITE)
    } else if hovered {
        (COL_PILL_HOVER, COL_ACCENT, COL_TEXT)
    } else {
        (COL_PILL, COL_CARD_BORDER, COL_TEXT)
    };
    fill_round_rect(hdc, rc, 12, fill, Some(border));
    draw_text(
        hdc,
        label,
        rect(rc.left + 10, rc.top, rc.right - 22, rc.bottom),
        font,
        text_col,
        DT_LEFT.0,
    );
    // Crisp vector chevron on the right edge (up when open, down when closed)
    let cx = rc.right - 13;
    let cy = (rc.top + rc.bottom) / 2;
    let pen = CreatePen(PS_SOLID, 2, if open || hovered { COL_ACCENT_HI } else { COL_TEXT_DIM });
    let old_p = SelectObject(hdc, pen);
    if open {
        let _ = MoveToEx(hdc, cx - 4, cy + 2, None);
        let _ = LineTo(hdc, cx, cy - 2);
        let _ = LineTo(hdc, cx + 4, cy + 2);
    } else {
        let _ = MoveToEx(hdc, cx - 4, cy - 2, None);
        let _ = LineTo(hdc, cx, cy + 2);
        let _ = LineTo(hdc, cx + 4, cy - 2);
    }
    SelectObject(hdc, old_p);
    let _ = DeleteObject(pen);
}

unsafe fn draw_ddl_item(hdc: HDC, rc: RECT, label: &str, active: bool, hovered: bool, font: HFONT) {
    if active || hovered {
        let fill = if active { COL_ACCENT_SOFT } else { COL_PILL_HOVER };
        let border = if active { Some(COL_ACCENT) } else { None };
        fill_round_rect(hdc, rc, 8, fill, border);
    }
    if active {
        let cy = (rc.top + rc.bottom) / 2;
        let b = CreateSolidBrush(COL_ACCENT_HI);
        let p = HPEN(GetStockObject(NULL_PEN).0);
        let ob = SelectObject(hdc, b);
        let op = SelectObject(hdc, p);
        let _ = Ellipse(hdc, rc.left + 8, cy - 3, rc.left + 14, cy + 3);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(b);
    }
    draw_text(
        hdc,
        label,
        rect(rc.left + 20, rc.top, rc.right - 8, rc.bottom),
        font,
        if active { COL_WHITE } else { COL_TEXT },
        DT_LEFT.0,
    );
}

unsafe fn draw_pill_btn(hdc: HDC, rc: RECT, label: &str, active: bool, hovered: bool, font: HFONT) {
    let (fill, border, text_col) = if active {
        (COL_ACCENT_SOFT, COL_ACCENT_HI, COL_WHITE)
    } else if hovered {
        (COL_PILL_HOVER, COL_ACCENT, COL_TEXT)
    } else {
        (COL_PILL, COL_CARD_BORDER, COL_TEXT_DIM)
    };
    fill_round_rect(hdc, rc, 14, fill, Some(border));
    draw_text(hdc, label, rc, font, text_col, DT_CENTER.0);
}

unsafe fn draw_slider(hdc: HDC, rc: RECT, norm: f32, active: bool) {
    let cy = (rc.top + rc.bottom) / 2;
    let pad = 8;
    let x0 = rc.left + pad;
    let x1 = (rc.right - pad).max(x0 + 1);
    let frac = norm.clamp(0.0, 1.0);
    let thumb_x = x0 + ((x1 - x0) as f32 * frac).round() as i32;

    fill_round_rect(hdc, rect(x0, cy - 3, x1, cy + 3), 6, COL_TRACK, None);
    if thumb_x > x0 {
        fill_round_rect(hdc, rect(x0, cy - 3, thumb_x, cy + 3), 6, COL_ACCENT, None);
    }

    let r = if active { 8 } else { 7 };
    let b = CreateSolidBrush(if active { COL_WHITE } else { COL_ACCENT_HI });
    let p = CreatePen(PS_SOLID, 2, COL_ACCENT);
    let ob = SelectObject(hdc, b);
    let op = SelectObject(hdc, p);
    let _ = Ellipse(hdc, thumb_x - r, cy - r, thumb_x + r, cy + r);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(b);
    let _ = DeleteObject(p);
}

unsafe fn draw_toggle(hdc: HDC, x: i32, y: i32, on: bool, hovered: bool) {
    let track = rect(x, y, x + 38, y + 20);
    let fill = if on { COL_ACCENT } else { COL_TRACK };
    let border = if hovered { Some(COL_ACCENT_HI) } else { None };
    fill_round_rect(hdc, track, 20, fill, border);

    let kx = if on { x + 20 } else { x + 2 };
    let kb = CreateSolidBrush(COL_WHITE);
    let kp = HPEN(GetStockObject(NULL_PEN).0);
    let ob = SelectObject(hdc, kb);
    let op = SelectObject(hdc, kp);
    let _ = Ellipse(hdc, kx, y + 2, kx + 16, y + 18);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    let _ = DeleteObject(kb);
    // Keep NULL_BRUSH import active only if needed; avoid unused warning
    let _ = NULL_BRUSH;
}

fn update_slider_from_x(st: &mut SettingsDialogState, id: HitId, x: i32) {
    let Some(hit) = st.hits.iter().find(|h| h.id == id) else {
        return;
    };
    let x0 = hit.rc.left + 8;
    let x1 = (hit.rc.right - 8).max(x0 + 1);
    let frac = ((x - x0) as f32 / (x1 - x0) as f32).clamp(0.0, 1.0);
    match id {
        HitId::SliderSpeed => st.draft.animation_speed = (1.0 + frac * 9.0).round() as u32,
        HitId::SliderScale => {
            let raw = (30.0 + frac * 120.0).round() as u32;
            st.draft.whale_scale = ((raw + 2) / 5) * 5;
        }
        HitId::SliderGlow => st.draft.glow_intensity = (frac * 100.0).round() as u32,
        _ => {}
    }
    st.draft.sanitize();
    st.saved_flash = false;
}

fn hotkey_field_mut(s: &mut Settings, id: HitId) -> Option<&mut String> {
    match id {
        HitId::HotkeyHide => Some(&mut s.hotkey_toggle_hide),
        HitId::HotkeyWhale => Some(&mut s.hotkey_char_whale),
        HitId::HotkeyNaut => Some(&mut s.hotkey_char_nautilus),
        HitId::HotkeyAmumu => Some(&mut s.hotkey_char_amumu),
        _ => None,
    }
}

fn vk_to_key_token(vk: u32) -> Option<String> {
    match vk {
        0x41..=0x5A => Some(((vk as u8) as char).to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        0x70..=0x7B => Some(format!("F{}", vk - 0x6F)),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x20 => Some("Space".to_string()),
        0x09 => Some("Tab".to_string()),
        0x2D => Some("Insert".to_string()),
        0x24 => Some("Home".to_string()),
        0x23 => Some("End".to_string()),
        0x21 => Some("PageUp".to_string()),
        0x22 => Some("PageDown".to_string()),
        0x25 => Some("Left".to_string()),
        0x26 => Some("Up".to_string()),
        0x27 => Some("Right".to_string()),
        0x28 => Some("Down".to_string()),
        0xBD => Some("-".to_string()),
        0xBB => Some("=".to_string()),
        0xDB => Some("[".to_string()),
        0xDD => Some("]".to_string()),
        0xBA => Some(";".to_string()),
        0xDE => Some("'".to_string()),
        0xBC => Some(",".to_string()),
        0xBE => Some(".".to_string()),
        0xBF => Some("/".to_string()),
        0xC0 => Some("`".to_string()),
        _ => None,
    }
}

unsafe fn handle_click(hwnd: HWND, st: &mut SettingsDialogState, x: i32, y: i32) {
    // 1. If a dropdown popup is open, hit-test popup items first
    if st.open_ddl.is_some() {
        if let Some(pick) = st.ddl_hits.iter().find(|h| pt_in_rect(h.rc, x, y)).map(|h| h.id) {
            match pick {
                HitId::DdlPickGroup(grp) => {
                    st.active_group = grp;
                    if st.draft.character.group() != grp {
                        if let Some(&first) = CharacterKind::in_group(grp).first() {
                            st.draft.character = first;
                        }
                    }
                    st.saved_flash = false;
                }
                HitId::DdlPickChar(kind) => {
                    st.draft.character = kind;
                    st.active_group = kind.group();
                    st.saved_flash = false;
                }
                _ => {}
            }
            st.open_ddl = None;
            st.hover = None;
            let _ = InvalidateRect(hwnd, None, false);
            return;
        }
        // Clicked outside popup: if clicking the other DDL button, swap; otherwise just close popup
        let clicked_base = st.hits.iter().find(|h| pt_in_rect(h.rc, x, y)).map(|h| h.id);
        match (st.open_ddl, clicked_base) {
            (Some(OpenDdl::Group), Some(HitId::DdlChar)) => {
                st.open_ddl = Some(OpenDdl::Character);
            }
            (Some(OpenDdl::Character), Some(HitId::DdlGroup)) => {
                st.open_ddl = Some(OpenDdl::Group);
            }
            _ => {
                st.open_ddl = None;
            }
        }
        let _ = InvalidateRect(hwnd, None, false);
        return;
    }

    let clicked = st.hits.iter().find(|h| pt_in_rect(h.rc, x, y)).map(|h| h.id);
    if !matches!(
        clicked,
        Some(HitId::HotkeyHide | HitId::HotkeyWhale | HitId::HotkeyNaut | HitId::HotkeyAmumu)
    ) {
        st.capturing_hk = None;
    }

    let Some(id) = clicked else {
        let _ = InvalidateRect(hwnd, None, false);
        return;
    };

    match id {
        HitId::LangEn => {
            st.draft.language = Language::En;
            st.saved_flash = false;
        }
        HitId::LangVi => {
            st.draft.language = Language::Vi;
            st.saved_flash = false;
        }
        HitId::QuickChar(kind) => {
            st.draft.character = kind;
            st.active_group = kind.group();
            st.saved_flash = false;
        }
        HitId::DdlGroup => {
            st.open_ddl = Some(OpenDdl::Group);
        }
        HitId::DdlChar => {
            st.open_ddl = Some(OpenDdl::Character);
        }
        HitId::DdlPickGroup(_) | HitId::DdlPickChar(_) => {}
        HitId::ModeA => {
            st.draft.animation_mode = AnimationMode::ModeA;
            st.saved_flash = false;
        }
        HitId::ModeB => {
            st.draft.animation_mode = AnimationMode::ModeB;
            st.saved_flash = false;
        }
        HitId::MonAll => {
            st.draft.monitor_selection = "All".to_string();
            st.saved_flash = false;
        }
        HitId::MonIdx(i) => {
            let mut flags: Vec<bool> = (0..st.monitors.len())
                .map(|idx| is_monitor_selected(&st.monitors, idx, &st.draft.monitor_selection))
                .collect();
            if i < flags.len() {
                let next = !flags[i];
                if next || flags.iter().filter(|&&f| f).count() > 1 {
                    flags[i] = next;
                }
                st.draft.monitor_selection = format_monitor_selection(&st.monitors, &flags);
                st.saved_flash = false;
            }
        }
        HitId::SliderSpeed | HitId::SliderScale | HitId::SliderGlow => {
            st.dragging = Some(id);
            SetCapture(hwnd);
            update_slider_from_x(st, id, x);
        }
        HitId::DensityLow => {
            st.draft.particle_density = ParticleDensity::Low;
            st.saved_flash = false;
        }
        HitId::DensityMed => {
            st.draft.particle_density = ParticleDensity::Medium;
            st.saved_flash = false;
        }
        HitId::DensityHigh => {
            st.draft.particle_density = ParticleDensity::High;
            st.saved_flash = false;
        }
        HitId::Fps30 => {
            st.draft.frame_rate = 30;
            st.saved_flash = false;
        }
        HitId::Fps60 => {
            st.draft.frame_rate = 60;
            st.saved_flash = false;
        }
        HitId::ToggleTop => {
            st.draft.always_on_top = !st.draft.always_on_top;
            st.saved_flash = false;
        }
        HitId::ToggleClick => {
            st.draft.click_through = !st.draft.click_through;
            st.saved_flash = false;
        }
        HitId::ToggleStartup => {
            st.draft.start_with_windows = !st.draft.start_with_windows;
            st.saved_flash = false;
        }
        HitId::ToggleFullscreen => {
            st.draft.pause_on_fullscreen = !st.draft.pause_on_fullscreen;
            st.saved_flash = false;
        }
        HitId::HotkeyHide | HitId::HotkeyWhale | HitId::HotkeyNaut | HitId::HotkeyAmumu => {
            st.capturing_hk = Some(id);
        }
        HitId::BtnHelp => {
            show_help_about_dialog(
                st.draft.language == Language::Vi,
                st.draft.hotkey_toggle_hide.clone(),
                st.draft.hotkey_char_whale.clone(),
                st.draft.hotkey_char_nautilus.clone(),
                st.draft.hotkey_char_amumu.clone(),
            );
        }
        HitId::BtnReset => {
            st.draft = Settings::default();
            st.active_group = st.draft.character.group();
            st.open_ddl = None;
            *st.shared.lock().unwrap() = st.draft.clone();
            st.saved_flash = true;
            let _ = PostMessageW(st.owner_hwnd, WM_APP_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
        }
        HitId::BtnApply => {
            st.draft.sanitize();
            *st.shared.lock().unwrap() = st.draft.clone();
            st.saved_flash = true;
            let _ = PostMessageW(st.owner_hwnd, WM_APP_SETTINGS_CHANGED, WPARAM(0), LPARAM(0));
        }
        HitId::BtnClose => {
            let _ = DestroyWindow(hwnd);
            return;
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsDialogState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *state_ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_modern_ui(hwnd, st);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if !st.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                st.tracking_mouse = true;
            }
            if let Some(drag_id) = st.dragging {
                update_slider_from_x(st, drag_id, x);
                let _ = InvalidateRect(hwnd, None, false);
            } else {
                let next_hover = if st.open_ddl.is_some() {
                    st.ddl_hits
                        .iter()
                        .find(|h| pt_in_rect(h.rc, x, y))
                        .or_else(|| st.hits.iter().find(|h| pt_in_rect(h.rc, x, y)))
                        .map(|h| h.id)
                } else {
                    st.hits.iter().find(|h| pt_in_rect(h.rc, x, y)).map(|h| h.id)
                };
                if next_hover != st.hover {
                    st.hover = next_hover;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            st.tracking_mouse = false;
            if st.hover.is_some() {
                st.hover = None;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if st.hover.is_some() || st.dragging.is_some() {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(hand);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            handle_click(hwnd, st, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging.is_some() {
                st.dragging = None;
                let _ = ReleaseCapture();
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if st.open_ddl.is_some() && wparam.0 as u32 == 0x1B {
                st.open_ddl = None;
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(hk_id) = st.capturing_hk {
                let vk = wparam.0 as u32;
                if vk == 0x1B {
                    // Escape cancels capture
                    st.capturing_hk = None;
                } else if vk == 0x08 || vk == 0x2E {
                    // Backspace or Delete disables this hotkey
                    if let Some(field) = hotkey_field_mut(&mut st.draft, hk_id) {
                        field.clear();
                    }
                    st.capturing_hk = None;
                    st.saved_flash = false;
                } else if let Some(key_tok) = vk_to_key_token(vk) {
                    let mut parts: Vec<String> = Vec::with_capacity(4);
                    if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                        parts.push("Ctrl".to_string());
                    }
                    if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
                        parts.push("Shift".to_string());
                    }
                    if (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
                        parts.push("Alt".to_string());
                    }
                    parts.push(key_tok);
                    let raw = parts.join("+");
                    let normalized = normalize_hotkey(&raw, "");
                    if let Some(field) = hotkey_field_mut(&mut st.draft, hk_id) {
                        *field = normalized;
                    }
                    st.capturing_hk = None;
                    st.saved_flash = false;
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            // Keep unused POINT cleanly scoped if needed
            let _ = POINT::default();
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(state_ptr);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
