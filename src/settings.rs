//! Configuration persistence (`config.toml`) and native Win32 Settings window.

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_BAR_CLASSES, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX,
    TBM_SETPOS, TBM_SETRANGE, TBM_SETTICFREQ, TBS_AUTOTICKS, TBS_HORZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, PostMessageW, RegisterClassExW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, BM_GETCHECK, BM_SETCHECK,
    BS_AUTOCHECKBOX, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST,
    CREATESTRUCTW, ES_AUTOHSCROLL, GWLP_USERDATA, HMENU, SW_SHOW, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_HSCROLL, WM_NCCREATE, WM_SETFONT, WM_USER, WNDCLASSEXW, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

/// Win32 trackbar `TBM_GETPOS` equals `WM_USER` (0x0400).
const TBM_GETPOS: u32 = WM_USER;

use crate::display::{format_monitor_selection, is_monitor_selected, MonitorInfo};
use crate::platform::windows::{show_help_about_dialog, to_wide, APP_VERSION};
use crate::window::WM_APP_SETTINGS_CHANGED;

const SETTINGS_CLASS_NAME: &str = "HoloWhaleSettingsWindow";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterKind {
    Whale,
    Nautilus,
    Amumu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimationMode {
    ModeA,
    ModeB,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParticleDensity {
    Low,
    Medium,
    High,
}

impl ParticleDensity {
    pub fn particle_count(self) -> usize {
        match self {
            ParticleDensity::Low => 2_000,
            ParticleDensity::Medium => 5_000,
            ParticleDensity::High => 12_000,
        }
    }
}

pub const DEFAULT_HOTKEY_TOGGLE_HIDE: &str = "Ctrl+Shift+E";
pub const DEFAULT_HOTKEY_CHAR_WHALE: &str = "Ctrl+Shift+1";
pub const DEFAULT_HOTKEY_CHAR_NAUTILUS: &str = "Ctrl+Shift+2";
pub const DEFAULT_HOTKEY_CHAR_AMUMU: &str = "Ctrl+Shift+3";

/// Parse a human-readable hotkey string (e.g. `"Ctrl+Shift+E"`, `"ctrl, shift, 1"`, `"Alt+F9"`)
/// into Win32 `(modifiers_with_norepeat, vk_code)`. Returns `None` if blank, `"None"`, or invalid.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_SHIFT: u32 = 0x0004;
    const MOD_WIN: u32 = 0x0008;
    const MOD_NOREPEAT: u32 = 0x4000;

    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
    {
        return None;
    }

    let mut mods: u32 = 0;
    let mut vk: Option<u32> = None;

    for raw in trimmed.split(|c: char| c == '+' || c == ',' || c.is_whitespace()) {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        let low = tok.to_ascii_lowercase();
        match low.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "alt" => mods |= MOD_ALT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return None; // Only one primary key allowed per combo
                }
                vk = parse_vk(&low);
                vk?;
            }
        }
    }

    let key = vk?;
    Some((mods | MOD_NOREPEAT, key))
}

fn parse_vk(low: &str) -> Option<u32> {
    if low.len() == 1 {
        let b = low.as_bytes()[0];
        return match b {
            b'a'..=b'z' => Some((b - b'a' + 0x41) as u32),
            b'0'..=b'9' => Some(b as u32),
            b'-' => Some(0xBD),
            b'=' => Some(0xBB),
            b'[' => Some(0xDB),
            b']' => Some(0xDD),
            b';' => Some(0xBA),
            b'\'' => Some(0xDE),
            b',' => Some(0xBC),
            b'.' => Some(0xBE),
            b'/' => Some(0xBF),
            b'`' => Some(0xC0),
            _ => None,
        };
    }
    if let Some(rest) = low.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    if let Some(rest) = low.strip_prefix("numpad") {
        if let Ok(n) = rest.parse::<u32>() {
            if n <= 9 {
                return Some(0x60 + n);
            }
        }
    }
    match low {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "insert" | "ins" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        _ => None,
    }
}

/// Canonicalize a valid hotkey string (e.g. `"ctrl, shift, e"` -> `"Ctrl+Shift+E"`).
/// Blank / `"None"` becomes `""`. Invalid specs fall back to `fallback`.
pub fn normalize_hotkey(spec: &str, fallback: &str) -> String {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
    {
        return String::new();
    }
    let Some((mods, vk)) = parse_hotkey(trimmed) else {
        return fallback.to_string();
    };
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if mods & 0x0002 != 0 {
        parts.push("Ctrl".to_string());
    }
    if mods & 0x0004 != 0 {
        parts.push("Shift".to_string());
    }
    if mods & 0x0001 != 0 {
        parts.push("Alt".to_string());
    }
    if mods & 0x0008 != 0 {
        parts.push("Win".to_string());
    }
    let key_name = match vk {
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        0x20 => "Space".to_string(),
        0x09 => "Tab".to_string(),
        0x1B => "Esc".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x25 => "Left".to_string(),
        0x26 => "Up".to_string(),
        0x27 => "Right".to_string(),
        0x28 => "Down".to_string(),
        0xBD => "-".to_string(),
        0xBB => "=".to_string(),
        0xDB => "[".to_string(),
        0xDD => "]".to_string(),
        0xBA => ";".to_string(),
        0xDE => "'".to_string(),
        0xBC => ",".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        _ => return fallback.to_string(),
    };
    parts.push(key_name);
    parts.join("+")
}

/// Complete persisted application configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub character: CharacterKind,
    pub animation_mode: AnimationMode,
    pub animation_speed: u32,
    pub whale_scale: u32,
    pub particle_density: ParticleDensity,
    pub glow_intensity: u32,
    pub frame_rate: u32,
    pub monitor_selection: String,
    pub always_on_top: bool,
    pub click_through: bool,
    pub start_with_windows: bool,
    pub pause_on_fullscreen: bool,
    pub hotkey_toggle_hide: String,
    pub hotkey_char_whale: String,
    pub hotkey_char_nautilus: String,
    pub hotkey_char_amumu: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            character: CharacterKind::Whale,
            animation_mode: AnimationMode::ModeA,
            animation_speed: 5,
            whale_scale: 100,
            particle_density: ParticleDensity::Medium,
            glow_intensity: 75,
            frame_rate: 30,
            monitor_selection: "All".to_string(),
            always_on_top: true,
            click_through: true,
            start_with_windows: false,
            pause_on_fullscreen: true,
            hotkey_toggle_hide: DEFAULT_HOTKEY_TOGGLE_HIDE.to_string(),
            hotkey_char_whale: DEFAULT_HOTKEY_CHAR_WHALE.to_string(),
            hotkey_char_nautilus: DEFAULT_HOTKEY_CHAR_NAUTILUS.to_string(),
            hotkey_char_amumu: DEFAULT_HOTKEY_CHAR_AMUMU.to_string(),
        }
    }
}

impl Settings {
    /// Enforce all documented setting bounds so hand-edited configs cannot
    /// produce invalid speeds, scales, frame rates, or hotkey strings.
    pub fn sanitize(&mut self) {
        self.animation_speed = self.animation_speed.clamp(1, 10);
        self.whale_scale = self.whale_scale.clamp(30, 150);
        self.glow_intensity = self.glow_intensity.clamp(0, 100);
        self.frame_rate = if self.frame_rate >= 45 { 60 } else { 30 };
        if self.monitor_selection.trim().is_empty() {
            self.monitor_selection = "All".to_string();
        }
        self.hotkey_toggle_hide =
            normalize_hotkey(&self.hotkey_toggle_hide, DEFAULT_HOTKEY_TOGGLE_HIDE);
        self.hotkey_char_whale =
            normalize_hotkey(&self.hotkey_char_whale, DEFAULT_HOTKEY_CHAR_WHALE);
        self.hotkey_char_nautilus =
            normalize_hotkey(&self.hotkey_char_nautilus, DEFAULT_HOTKEY_CHAR_NAUTILUS);
        self.hotkey_char_amumu =
            normalize_hotkey(&self.hotkey_char_amumu, DEFAULT_HOTKEY_CHAR_AMUMU);
    }

    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(mut s) => {
                    s.sanitize();
                    info!("Loaded settings from {}", path.display());
                    s
                }
                Err(err) => {
                    warn!("Invalid config at {} ({err}); using defaults", path.display());
                    Self::default()
                }
            },
            Err(_) => {
                let s = Self::default();
                let _ = s.save(path);
                s
            }
        }
    }

    /// Atomically persist settings to `path` via write-temp + rename.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut clean = self.clone();
        clean.sanitize();
        let body = toml::to_string_pretty(&clean)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        let header = "# HoloWhale Desktop Configuration\n\n";
        let full = format!("{header}{body}");

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }

        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, full).map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, path).or_else(|_| {
            // Fallback on Windows if target exists and rename cannot replace directly.
            fs::copy(&tmp, path)
                .map(|_| {
                    let _ = fs::remove_file(&tmp);
                })
                .map_err(|e| format!("Failed to replace {}: {e}", path.display()))
        })
    }

    pub fn default_config_path() -> PathBuf {
        // Always store `config.toml` next to the executable so "Start with Windows"
        // works even when Windows launches the app with System32 as working directory.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("config.toml");
            }
        }
        PathBuf::from("config.toml")
    }
}

// --- Native Win32 Settings Window ---

const ID_CHAR_COMBO: i32 = 100;
const ID_MODE_COMBO: i32 = 101;
const ID_SPEED_SLIDER: i32 = 102;
const ID_SPEED_VALUE: i32 = 103;
const ID_SCALE_SLIDER: i32 = 104;
const ID_SCALE_VALUE: i32 = 105;
const ID_DENSITY_COMBO: i32 = 106;
const ID_GLOW_SLIDER: i32 = 107;
const ID_GLOW_VALUE: i32 = 108;
const ID_FPS_COMBO: i32 = 109;
const ID_MON_ALL_CHECK: i32 = 110;
const ID_TOP_CHECK: i32 = 111;
const ID_CLICK_CHECK: i32 = 112;
const ID_STARTUP_CHECK: i32 = 113;
const ID_FULLSCREEN_CHECK: i32 = 114;
const ID_BTN_APPLY: i32 = 115;
const ID_BTN_RESET: i32 = 116;
const ID_BTN_CLOSE: i32 = 117;
const ID_BTN_HELP: i32 = 122;
const ID_HK_HIDE_EDIT: i32 = 118;
const ID_HK_WHALE_EDIT: i32 = 119;
const ID_HK_NAUT_EDIT: i32 = 120;
const ID_HK_AMUMU_EDIT: i32 = 121;
const ID_MON_CHECK_BASE: i32 = 130; // 130..135 for up to 6 connected monitors
const MAX_UI_MONITORS: usize = 6;

struct SettingsDialogState {
    owner_hwnd: HWND,
    shared: Arc<Mutex<Settings>>,
    monitors: Vec<MonitorInfo>,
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
                if windows::Win32::UI::WindowsAndMessaging::IsWindow(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    return;
                }
            }
            self.hwnd = None;
        }

        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
            };
            let _ = InitCommonControlsEx(&icc);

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
                hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut c_void),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let ui_monitors: Vec<MonitorInfo> =
                monitors.iter().take(MAX_UI_MONITORS).cloned().collect();
            let extra_mon_h = (ui_monitors.len() as i32) * 24;

            let state = Box::new(SettingsDialogState {
                owner_hwnd,
                shared: Arc::clone(&self.shared),
                monitors: ui_monitors.clone(),
            });
            let state_ptr = Box::into_raw(state) as *const c_void;

            let title = to_wide(&format!("HoloWhale Desktop v{APP_VERSION} - Settings"));
            match CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                160,
                40,
                470,
                636 + extra_mon_h,
                None,
                None,
                hinstance,
                Some(state_ptr),
            ) {
                Ok(hwnd) => {
                    populate_controls(hwnd, hinstance, current, &ui_monitors);
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                    self.hwnd = Some(hwnd);
                }
                Err(e) => {
                    let _ = Box::from_raw(state_ptr as *mut SettingsDialogState);
                    warn!("Failed to create settings window: {e}");
                }
            }
        }
    }
}

unsafe fn populate_controls(
    parent: HWND,
    hinst: HINSTANCE,
    settings: &Settings,
    monitors: &[MonitorInfo],
) {
    let font = GetStockObject(DEFAULT_GUI_FONT);
    let set_font = |h: HWND| {
        SendMessageW(h, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    };

    let make_label = |x: i32, y: i32, w: i32, text: &str, id: i32| -> HWND {
        let cls = to_wide("STATIC");
        let txt = to_wide(text);
        let h = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(txt.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            x,
            y + 3,
            w,
            20,
            parent,
            HMENU(id as isize as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h);
        h
    };

    let make_combo = |x: i32, y: i32, w: i32, id: i32, items: &[String], selected: usize| -> HWND {
        let cls = to_wide("COMBOBOX");
        let empty = to_wide("");
        let h = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(empty.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
            x,
            y,
            w,
            180,
            parent,
            HMENU(id as isize as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h);
        for item in items {
            let w_item = to_wide(item);
            SendMessageW(h, CB_ADDSTRING, WPARAM(0), LPARAM(w_item.as_ptr() as isize));
        }
        SendMessageW(h, CB_SETCURSEL, WPARAM(selected), LPARAM(0));
        h
    };

    let make_slider =
        |x: i32, y: i32, w: i32, id: i32, min: i32, max: i32, val: i32, tick: i32| -> HWND {
            let cls = to_wide("msctls_trackbar32");
            let empty = to_wide("");
            let h = CreateWindowExW(
                Default::default(),
                PCWSTR(cls.as_ptr()),
                PCWSTR(empty.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        TBS_HORZ | TBS_AUTOTICKS,
                    ),
                x,
                y,
                w,
                26,
                parent,
                HMENU(id as isize as *mut c_void),
                hinst,
                None,
            )
            .unwrap_or_default();
            let range = ((max as u32) << 16) | ((min as u32) & 0xFFFF);
            SendMessageW(h, TBM_SETRANGE, WPARAM(1), LPARAM(range as isize));
            SendMessageW(h, TBM_SETTICFREQ, WPARAM(tick as usize), LPARAM(0));
            SendMessageW(h, TBM_SETPOS, WPARAM(1), LPARAM(val as isize));
            h
        };

    let make_check = |x: i32, y: i32, w: i32, text: &str, id: i32, checked: bool| -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        let h = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(txt.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
            x,
            y,
            w,
            22,
            parent,
            HMENU(id as isize as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h);
        SendMessageW(h, BM_SETCHECK, WPARAM(if checked { 1 } else { 0 }), LPARAM(0));
        h
    };

    let make_button = |x: i32, y: i32, w: i32, text: &str, id: i32| -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        let h = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(txt.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
            x,
            y,
            w,
            28,
            parent,
            HMENU(id as isize as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h);
        h
    };

    let make_edit = |x: i32, y: i32, w: i32, text: &str, id: i32| -> HWND {
        let cls = to_wide("EDIT");
        let txt = to_wide(text);
        let h = CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(txt.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            x,
            y,
            w,
            22,
            parent,
            HMENU(id as isize as *mut c_void),
            hinst,
            None,
        )
        .unwrap_or_default();
        set_font(h);
        h
    };

    let mut y = 16;
    let row = 36;

    // 0. Character
    make_label(18, y, 140, "Character:", 0);
    make_combo(
        165,
        y,
        255,
        ID_CHAR_COMBO,
        &[
            "Holographic Whale (Default)".to_string(),
            "Nautilus (Titan of the Depths)".to_string(),
            "Amumu (The Sad Mummy)".to_string(),
        ],
        match settings.character {
            CharacterKind::Whale => 0,
            CharacterKind::Nautilus => 1,
            CharacterKind::Amumu => 2,
        },
    );
    y += row;

    // 1. Animation Mode
    make_label(18, y, 140, "Animation Mode:", 0);
    make_combo(
        165,
        y,
        255,
        ID_MODE_COMBO,
        &[
            "Mode A - 2D Side-View Swimming".to_string(),
            "Mode B - 3D Holographic Swimming".to_string(),
        ],
        match settings.animation_mode {
            AnimationMode::ModeA => 0,
            AnimationMode::ModeB => 1,
        },
    );
    y += row;

    // 2. Animation Speed
    make_label(18, y, 140, "Animation Speed:", 0);
    make_slider(165, y, 200, ID_SPEED_SLIDER, 1, 10, settings.animation_speed as i32, 1);
    make_label(375, y, 50, &format!("{}", settings.animation_speed), ID_SPEED_VALUE);
    y += row;

    // 3. Whale Scale
    make_label(18, y, 140, "Whale Scale:", 0);
    make_slider(165, y, 200, ID_SCALE_SLIDER, 30, 150, settings.whale_scale as i32, 15);
    make_label(375, y, 50, &format!("{}%", settings.whale_scale), ID_SCALE_VALUE);
    y += row;

    // 4. Particle Density
    make_label(18, y, 140, "Particle Density:", 0);
    make_combo(
        165,
        y,
        255,
        ID_DENSITY_COMBO,
        &[
            "Low (2,000 particles)".to_string(),
            "Medium (5,000 particles)".to_string(),
            "High (12,000 particles)".to_string(),
        ],
        match settings.particle_density {
            ParticleDensity::Low => 0,
            ParticleDensity::Medium => 1,
            ParticleDensity::High => 2,
        },
    );
    y += row;

    // 5. Glow Intensity
    make_label(18, y, 140, "Glow Intensity:", 0);
    make_slider(165, y, 200, ID_GLOW_SLIDER, 0, 100, settings.glow_intensity as i32, 10);
    make_label(375, y, 50, &format!("{}%", settings.glow_intensity), ID_GLOW_VALUE);
    y += row;

    // 6. Frame Rate
    make_label(18, y, 140, "Frame Rate:", 0);
    make_combo(
        165,
        y,
        255,
        ID_FPS_COMBO,
        &["30 FPS (Recommended)".to_string(), "60 FPS".to_string()],
        if settings.frame_rate >= 45 { 1 } else { 0 },
    );
    y += row;

    // 7. Monitor Selection (All, or any subset of Monitor 1, 2, 3, ...)
    make_label(18, y, 420, "Active Monitors (pick 1, 2, 3, any combination, or All):", 0);
    y += 22;
    let is_all = settings.monitor_selection.eq_ignore_ascii_case("All");
    make_check(
        26,
        y,
        405,
        "All Monitors (Continuous Virtual Desktop)",
        ID_MON_ALL_CHECK,
        is_all,
    );
    y += 24;
    for (idx, m) in monitors.iter().take(MAX_UI_MONITORS).enumerate() {
        let checked = is_monitor_selected(monitors, idx, &settings.monitor_selection);
        make_check(
            42,
            y,
            395,
            &m.display_label(idx),
            ID_MON_CHECK_BASE + idx as i32,
            checked,
        );
        y += 24;
    }
    y += 10;

    // 8-11. Checkboxes
    make_check(18, y, 390, "Always on top of desktop windows", ID_TOP_CHECK, settings.always_on_top);
    y += 28;
    make_check(18, y, 390, "Click-through mouse interaction", ID_CLICK_CHECK, settings.click_through);
    y += 28;
    make_check(18, y, 390, "Start automatically with Windows", ID_STARTUP_CHECK, settings.start_with_windows);
    y += 28;
    make_check(
        18,
        y,
        390,
        "Pause animation when fullscreen application is running",
        ID_FULLSCREEN_CHECK,
        settings.pause_on_fullscreen,
    );
    y += 30;

    // 12. Global Hotkeys (2x2 compact grid: e.g. Ctrl+Shift+E, Alt+H, or blank to disable)
    make_label(18, y, 420, "Global Hotkeys (e.g. Ctrl+Shift+E, Alt+1, or blank to disable):", 0);
    y += 22;
    make_label(18, y, 92, "Hide / Show:", 0);
    make_edit(110, y, 108, &settings.hotkey_toggle_hide, ID_HK_HIDE_EDIT);
    make_label(232, y, 86, "Whale (1):", 0);
    make_edit(318, y, 108, &settings.hotkey_char_whale, ID_HK_WHALE_EDIT);
    y += 28;
    make_label(18, y, 92, "Nautilus (2):", 0);
    make_edit(110, y, 108, &settings.hotkey_char_nautilus, ID_HK_NAUT_EDIT);
    make_label(232, y, 86, "Amumu (3):", 0);
    make_edit(318, y, 108, &settings.hotkey_char_amumu, ID_HK_AMUMU_EDIT);
    y += 36;

    // Action buttons
    make_button(18, y, 96, "Reset", ID_BTN_RESET);
    make_button(122, y, 108, "Help / GitHub", ID_BTN_HELP);
    make_button(238, y, 102, "Apply && Save", ID_BTN_APPLY);
    make_button(348, y, 80, "Close", ID_BTN_CLOSE);
}

unsafe fn read_controls_into_settings(hwnd: HWND, monitors: &[MonitorInfo]) -> Settings {
    let combo_idx = |id: i32| -> usize {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            let r = SendMessageW(h, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
            if r >= 0 {
                return r as usize;
            }
        }
        0
    };
    let slider_val = |id: i32, default: u32| -> u32 {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            SendMessageW(h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as u32
        } else {
            default
        }
    };
    let check_val = |id: i32| -> bool {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            SendMessageW(h, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 != 0
        } else {
            false
        }
    };
    let edit_val = |id: i32| -> String {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            let len = GetWindowTextLengthW(h);
            if len > 0 {
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = GetWindowTextW(h, &mut buf) as usize;
                return String::from_utf16_lossy(&buf[..copied]);
            }
        }
        String::new()
    };

    let monitor_selection = if check_val(ID_MON_ALL_CHECK) || monitors.is_empty() {
        "All".to_string()
    } else {
        let flags: Vec<bool> = (0..monitors.len().min(MAX_UI_MONITORS))
            .map(|i| check_val(ID_MON_CHECK_BASE + i as i32))
            .collect();
        format_monitor_selection(monitors, &flags)
    };

    let mut s = Settings {
        character: match combo_idx(ID_CHAR_COMBO) {
            1 => CharacterKind::Nautilus,
            2 => CharacterKind::Amumu,
            _ => CharacterKind::Whale,
        },
        animation_mode: if combo_idx(ID_MODE_COMBO) == 1 {
            AnimationMode::ModeB
        } else {
            AnimationMode::ModeA
        },
        animation_speed: slider_val(ID_SPEED_SLIDER, 5),
        whale_scale: slider_val(ID_SCALE_SLIDER, 100),
        particle_density: match combo_idx(ID_DENSITY_COMBO) {
            0 => ParticleDensity::Low,
            2 => ParticleDensity::High,
            _ => ParticleDensity::Medium,
        },
        glow_intensity: slider_val(ID_GLOW_SLIDER, 75),
        frame_rate: if combo_idx(ID_FPS_COMBO) == 1 { 60 } else { 30 },
        monitor_selection,
        always_on_top: check_val(ID_TOP_CHECK),
        click_through: check_val(ID_CLICK_CHECK),
        start_with_windows: check_val(ID_STARTUP_CHECK),
        pause_on_fullscreen: check_val(ID_FULLSCREEN_CHECK),
        hotkey_toggle_hide: edit_val(ID_HK_HIDE_EDIT),
        hotkey_char_whale: edit_val(ID_HK_WHALE_EDIT),
        hotkey_char_nautilus: edit_val(ID_HK_NAUT_EDIT),
        hotkey_char_amumu: edit_val(ID_HK_AMUMU_EDIT),
    };
    s.sanitize();
    // Reflect canonicalized hotkey text back into the dialog inputs immediately.
    let set_edit = |id: i32, txt: &str| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            let w = to_wide(txt);
            let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        }
    };
    set_edit(ID_HK_HIDE_EDIT, &s.hotkey_toggle_hide);
    set_edit(ID_HK_WHALE_EDIT, &s.hotkey_char_whale);
    set_edit(ID_HK_NAUT_EDIT, &s.hotkey_char_nautilus);
    set_edit(ID_HK_AMUMU_EDIT, &s.hotkey_char_amumu);
    s
}

unsafe fn update_slider_labels(hwnd: HWND) {
    let set_text = |id: i32, txt: &str| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            let w = to_wide(txt);
            let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        }
    };
    if let Ok(h) = GetDlgItem(hwnd, ID_SPEED_SLIDER) {
        let v = SendMessageW(h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0;
        set_text(ID_SPEED_VALUE, &format!("{v}"));
    }
    if let Ok(h) = GetDlgItem(hwnd, ID_SCALE_SLIDER) {
        let v = SendMessageW(h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0;
        set_text(ID_SCALE_VALUE, &format!("{v}%"));
    }
    if let Ok(h) = GetDlgItem(hwnd, ID_GLOW_SLIDER) {
        let v = SendMessageW(h, TBM_GETPOS, WPARAM(0), LPARAM(0)).0;
        set_text(ID_GLOW_VALUE, &format!("{v}%"));
    }
}

unsafe fn apply_settings_to_controls(hwnd: HWND, s: &Settings, monitor_count: usize) {
    let set_combo = |id: i32, idx: usize| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            SendMessageW(h, CB_SETCURSEL, WPARAM(idx), LPARAM(0));
        }
    };
    let set_slider = |id: i32, val: u32| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            SendMessageW(h, TBM_SETPOS, WPARAM(1), LPARAM(val as isize));
        }
    };
    let set_check = |id: i32, checked: bool| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            SendMessageW(h, BM_SETCHECK, WPARAM(if checked { 1 } else { 0 }), LPARAM(0));
        }
    };

    set_combo(
        ID_CHAR_COMBO,
        match s.character {
            CharacterKind::Whale => 0,
            CharacterKind::Nautilus => 1,
            CharacterKind::Amumu => 2,
        },
    );
    set_combo(
        ID_MODE_COMBO,
        match s.animation_mode {
            AnimationMode::ModeA => 0,
            AnimationMode::ModeB => 1,
        },
    );
    set_slider(ID_SPEED_SLIDER, s.animation_speed);
    set_slider(ID_SCALE_SLIDER, s.whale_scale);
    set_combo(
        ID_DENSITY_COMBO,
        match s.particle_density {
            ParticleDensity::Low => 0,
            ParticleDensity::Medium => 1,
            ParticleDensity::High => 2,
        },
    );
    set_slider(ID_GLOW_SLIDER, s.glow_intensity);
    set_combo(ID_FPS_COMBO, if s.frame_rate >= 45 { 1 } else { 0 });
    set_check(ID_MON_ALL_CHECK, true);
    for i in 0..monitor_count.min(MAX_UI_MONITORS) {
        set_check(ID_MON_CHECK_BASE + i as i32, true);
    }
    set_check(ID_TOP_CHECK, s.always_on_top);
    set_check(ID_CLICK_CHECK, s.click_through);
    set_check(ID_STARTUP_CHECK, s.start_with_windows);
    set_check(ID_FULLSCREEN_CHECK, s.pause_on_fullscreen);
    let set_edit = |id: i32, txt: &str| {
        if let Ok(h) = GetDlgItem(hwnd, id) {
            let w = to_wide(txt);
            let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
        }
    };
    set_edit(ID_HK_HIDE_EDIT, &s.hotkey_toggle_hide);
    set_edit(ID_HK_WHALE_EDIT, &s.hotkey_char_whale);
    set_edit(ID_HK_NAUT_EDIT, &s.hotkey_char_nautilus);
    set_edit(ID_HK_AMUMU_EDIT, &s.hotkey_char_amumu);
    update_slider_labels(hwnd);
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

    match msg {
        WM_HSCROLL => {
            update_slider_labels(hwnd);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            match id {
                ID_MON_ALL_CHECK => {
                    if !state_ptr.is_null() {
                        let st = &*state_ptr;
                        let all_checked = GetDlgItem(hwnd, ID_MON_ALL_CHECK)
                            .map(|h| SendMessageW(h, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 != 0)
                            .unwrap_or(false);
                        if all_checked {
                            for i in 0..st.monitors.len().min(MAX_UI_MONITORS) {
                                if let Ok(h) = GetDlgItem(hwnd, ID_MON_CHECK_BASE + i as i32) {
                                    SendMessageW(h, BM_SETCHECK, WPARAM(1), LPARAM(0));
                                }
                            }
                        }
                    }
                }
                c if (ID_MON_CHECK_BASE..ID_MON_CHECK_BASE + MAX_UI_MONITORS as i32).contains(&c) => {
                    if !state_ptr.is_null() {
                        let st = &*state_ptr;
                        let count = st.monitors.len().min(MAX_UI_MONITORS);
                        let mut checked_count = 0usize;
                        for i in 0..count {
                            if let Ok(h) = GetDlgItem(hwnd, ID_MON_CHECK_BASE + i as i32) {
                                if SendMessageW(h, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 != 0 {
                                    checked_count += 1;
                                }
                            }
                        }
                        // Prevent leaving zero monitors selected.
                        if checked_count == 0 {
                            if let Ok(h) = GetDlgItem(hwnd, c) {
                                SendMessageW(h, BM_SETCHECK, WPARAM(1), LPARAM(0));
                            }
                            checked_count = 1;
                        }
                        if let Ok(all_h) = GetDlgItem(hwnd, ID_MON_ALL_CHECK) {
                            let is_all = count > 0 && checked_count == count;
                            SendMessageW(
                                all_h,
                                BM_SETCHECK,
                                WPARAM(if is_all { 1 } else { 0 }),
                                LPARAM(0),
                            );
                        }
                    }
                }
                ID_BTN_APPLY => {
                    if !state_ptr.is_null() {
                        let st = &*state_ptr;
                        let updated = read_controls_into_settings(hwnd, &st.monitors);
                        *st.shared.lock().unwrap() = updated;
                        let _ = PostMessageW(
                            st.owner_hwnd,
                            WM_APP_SETTINGS_CHANGED,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                ID_BTN_RESET => {
                    let defaults = Settings::default();
                    if !state_ptr.is_null() {
                        let st = &*state_ptr;
                        apply_settings_to_controls(hwnd, &defaults, st.monitors.len());
                        *st.shared.lock().unwrap() = defaults;
                        let _ = PostMessageW(
                            st.owner_hwnd,
                            WM_APP_SETTINGS_CHANGED,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                ID_BTN_HELP => {
                    if !state_ptr.is_null() {
                        let st = &*state_ptr;
                        let cur = read_controls_into_settings(hwnd, &st.monitors);
                        show_help_about_dialog(
                            cur.hotkey_toggle_hide,
                            cur.hotkey_char_whale,
                            cur.hotkey_char_nautilus,
                            cur.hotkey_char_amumu,
                        );
                    }
                }
                ID_BTN_CLOSE => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            if !state_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Box::from_raw(state_ptr);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
