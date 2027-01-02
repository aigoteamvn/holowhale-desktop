//! Native Win32 system tray icon and context menu.
//!
//! Creates a glowing cyan holographic whale icon programmatically via
//! `CreateIconIndirect` so no external `.ico` file is required.

use std::mem::size_of;

use tracing::{debug, warn};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenuEx, HICON, ICONINFO, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
};

use crate::display::{is_monitor_selected, MonitorInfo};
use crate::platform::windows::{to_wide, APP_VERSION};
use crate::settings::{AnimationMode, CharacterGroup, CharacterKind, Language, Settings};
use crate::window::WM_APP_TRAY;

const TRAY_UID: u32 = 1001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleVisible,
    TogglePause,
    SetCharacter(CharacterKind),
    SetLanguage(Language),
    SetModeA,
    SetModeB,
    SelectAllMonitors,
    ToggleMonitor(usize),
    SoloMonitor(usize),
    ToggleClickThrough,
    ToggleAlwaysOnTop,
    OpenSettings,
    OpenHelp,
    OpenGitHub,
    Exit,
}

const CMD_TOGGLE_VISIBLE: u32 = 2001;
const CMD_TOGGLE_PAUSE: u32 = 2002;
const CMD_MODE_A: u32 = 2003;
const CMD_MODE_B: u32 = 2004;
const CMD_TOGGLE_CLICK_THROUGH: u32 = 2005;
const CMD_TOGGLE_TOP: u32 = 2006;
const CMD_SETTINGS: u32 = 2007;
const CMD_EXIT: u32 = 2008;
const CMD_CHAR_WHALE: u32 = 2009;
const CMD_CHAR_DRAGONFLY: u32 = 2014;
const CMD_CHAR_FIREFLY: u32 = 2015;
const CMD_CHAR_CRICKET: u32 = 2016;
const CMD_CHAR_NAUTILUS: u32 = 2010;
const CMD_CHAR_AMUMU: u32 = 2011;
const CMD_CHAR_MISSFORTUNE: u32 = 2017;
const CMD_CHAR_SAMIRA: u32 = 2018;
const CMD_HELP: u32 = 2012;
const CMD_GITHUB: u32 = 2013;
const CMD_LANG_EN: u32 = 2019;
const CMD_LANG_VI: u32 = 2020;
const CMD_MON_ALL: u32 = 2100;
const CMD_MON_TOGGLE_BASE: u32 = 2101; // 2101..=2116
const CMD_MON_SOLO_BASE: u32 = 2201;   // 2201..=2216

pub struct TrayIcon {
    hwnd: HWND,
    icon: HICON,
    installed: bool,
}

impl TrayIcon {
    pub fn create(hwnd: HWND) -> Result<Self, String> {
        let icon = create_whale_tray_icon()?;
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: icon,
            ..Default::default()
        };

        let tip = to_wide(&format!("HoloWhale Desktop v{APP_VERSION}"));
        let len = tip.len().min(nid.szTip.len());
        nid.szTip[..len].copy_from_slice(&tip[..len]);

        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        if !ok {
            warn!("Shell_NotifyIconW(NIM_ADD) returned false; continuing without tray icon");
        } else {
            debug!("System tray icon installed");
        }

        Ok(Self {
            hwnd,
            icon,
            installed: ok,
        })
    }

    /// Display the native context menu at the cursor position and return the
    /// selected action, if any.
    pub fn show_context_menu(
        &self,
        settings: &Settings,
        monitors: &[MonitorInfo],
        visible: bool,
        paused: bool,
    ) -> Option<TrayAction> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;

            let check = |cond: bool| if cond { MF_STRING | MF_CHECKED } else { MF_STRING | MF_UNCHECKED };

            let add_item = |m, id: u32, text: &str, flags| {
                let w = to_wide(text);
                let _ = AppendMenuW(m, flags, id as usize, PCWSTR(w.as_ptr()));
            };

            let lang = settings.language;
            let with_hk = |label: &str, hk: &str| -> String {
                if hk.is_empty() {
                    label.to_string()
                } else {
                    format!("{label}\t{hk}")
                }
            };

            add_item(
                menu,
                CMD_TOGGLE_VISIBLE,
                &with_hk(
                    if visible {
                        lang.tr("Hide Overlay", "Ẩn Overlay")
                    } else {
                        lang.tr("Show Overlay", "Hiện Overlay")
                    },
                    &settings.hotkey_toggle_hide,
                ),
                MF_STRING,
            );
            add_item(
                menu,
                CMD_TOGGLE_PAUSE,
                if paused {
                    lang.tr("Resume Animation", "Tiếp tục hoạt ảnh")
                } else {
                    lang.tr("Pause Animation", "Tạm dừng hoạt ảnh")
                },
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            // Categorized Character Submenus: Animals & LoL Characters
            if let Ok(animal_menu) = CreatePopupMenu() {
                add_item(
                    animal_menu,
                    CMD_CHAR_WHALE,
                    &with_hk(CharacterKind::Whale.label(lang), &settings.hotkey_char_whale),
                    check(settings.character == CharacterKind::Whale),
                );
                add_item(
                    animal_menu,
                    CMD_CHAR_DRAGONFLY,
                    CharacterKind::Dragonfly.label(lang),
                    check(settings.character == CharacterKind::Dragonfly),
                );
                add_item(
                    animal_menu,
                    CMD_CHAR_FIREFLY,
                    CharacterKind::Firefly.label(lang),
                    check(settings.character == CharacterKind::Firefly),
                );
                add_item(
                    animal_menu,
                    CMD_CHAR_CRICKET,
                    CharacterKind::Cricket.label(lang),
                    check(settings.character == CharacterKind::Cricket),
                );
                let lbl = to_wide(CharacterGroup::Animal.label(lang));
                let _ = AppendMenuW(menu, MF_POPUP, animal_menu.0 as usize, PCWSTR(lbl.as_ptr()));
            }
            if let Ok(lol_menu) = CreatePopupMenu() {
                add_item(
                    lol_menu,
                    CMD_CHAR_NAUTILUS,
                    &with_hk("Nautilus (Titan of the Depths)", &settings.hotkey_char_nautilus),
                    check(settings.character == CharacterKind::Nautilus),
                );
                add_item(
                    lol_menu,
                    CMD_CHAR_AMUMU,
                    &with_hk("Amumu (The Sad Mummy)", &settings.hotkey_char_amumu),
                    check(settings.character == CharacterKind::Amumu),
                );
                add_item(
                    lol_menu,
                    CMD_CHAR_MISSFORTUNE,
                    "Miss Fortune (Bounty Hunter)",
                    check(settings.character == CharacterKind::MissFortune),
                );
                add_item(
                    lol_menu,
                    CMD_CHAR_SAMIRA,
                    "Samira (Desert Rose)",
                    check(settings.character == CharacterKind::Samira),
                );
                let lbl = to_wide(CharacterGroup::Lol.label(lang));
                let _ = AppendMenuW(menu, MF_POPUP, lol_menu.0 as usize, PCWSTR(lbl.as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(
                menu,
                CMD_MODE_A,
                lang.tr("Mode A: 2D Side-View", "Chế độ A: Bơi ngang 2D"),
                check(settings.animation_mode == AnimationMode::ModeA),
            );
            add_item(
                menu,
                CMD_MODE_B,
                lang.tr("Mode B: 3D Swimming", "Chế độ B: Bơi 3D"),
                check(settings.animation_mode == AnimationMode::ModeB),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            // Monitors submenu
            if let Ok(mon_menu) = CreatePopupMenu() {
                let is_all = settings.monitor_selection.eq_ignore_ascii_case("All");
                add_item(
                    mon_menu,
                    CMD_MON_ALL,
                    lang.tr("All Monitors", "Tất cả màn hình"),
                    check(is_all),
                );
                let _ = AppendMenuW(mon_menu, MF_SEPARATOR, 0, PCWSTR::null());
                for (i, m) in monitors.iter().take(16).enumerate() {
                    let active = is_monitor_selected(monitors, i, &settings.monitor_selection);
                    add_item(
                        mon_menu,
                        CMD_MON_TOGGLE_BASE + i as u32,
                        &format!("{} {}", lang.tr("Toggle", "Bật/Tắt"), m.display_label(i)),
                        check(active),
                    );
                }
                if monitors.len() > 1 {
                    let _ = AppendMenuW(mon_menu, MF_SEPARATOR, 0, PCWSTR::null());
                    for i in 0..monitors.len().min(16) {
                        add_item(
                            mon_menu,
                            CMD_MON_SOLO_BASE + i as u32,
                            &format!("{} {}", lang.tr("Only Monitor", "Chỉ màn hình"), i + 1),
                            MF_STRING,
                        );
                    }
                }
                let sub_label = to_wide(lang.tr("Monitors", "Màn hình"));
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    mon_menu.0 as usize,
                    PCWSTR(sub_label.as_ptr()),
                );
            }

            // Language submenu (English default / Tiếng Việt)
            if let Ok(lang_menu) = CreatePopupMenu() {
                add_item(lang_menu, CMD_LANG_EN, "English", check(lang == Language::En));
                add_item(lang_menu, CMD_LANG_VI, "Tiếng Việt", check(lang == Language::Vi));
                let sub_label = to_wide(lang.tr("Language", "Ngôn ngữ"));
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    lang_menu.0 as usize,
                    PCWSTR(sub_label.as_ptr()),
                );
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(
                menu,
                CMD_TOGGLE_CLICK_THROUGH,
                lang.tr("Click-Through", "Xuyên chuột"),
                check(settings.click_through),
            );
            add_item(
                menu,
                CMD_TOGGLE_TOP,
                lang.tr("Always on Top", "Luôn trên cùng"),
                check(settings.always_on_top),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(menu, CMD_SETTINGS, lang.tr("Settings...", "Cài đặt..."), MF_STRING);
            add_item(
                menu,
                CMD_HELP,
                &format!("{} (v{APP_VERSION})...", lang.tr("Help / Quick Guide", "Hướng dẫn nhanh")),
                MF_STRING,
            );
            add_item(
                menu,
                CMD_GITHUB,
                lang.tr("Open GitHub (Demos & Updates)", "Mở GitHub (Demo & Cập nhật)"),
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(menu, CMD_EXIT, lang.tr("Exit HoloWhale", "Thoát HoloWhale"), MF_STRING);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);

            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pt.x,
                pt.y,
                self.hwnd,
                None,
            )
            .0 as u32;

            let _ = DestroyMenu(menu);

            match cmd {
                CMD_TOGGLE_VISIBLE => Some(TrayAction::ToggleVisible),
                CMD_TOGGLE_PAUSE => Some(TrayAction::TogglePause),
                CMD_CHAR_WHALE => Some(TrayAction::SetCharacter(CharacterKind::Whale)),
                CMD_CHAR_DRAGONFLY => Some(TrayAction::SetCharacter(CharacterKind::Dragonfly)),
                CMD_CHAR_FIREFLY => Some(TrayAction::SetCharacter(CharacterKind::Firefly)),
                CMD_CHAR_CRICKET => Some(TrayAction::SetCharacter(CharacterKind::Cricket)),
                CMD_CHAR_NAUTILUS => Some(TrayAction::SetCharacter(CharacterKind::Nautilus)),
                CMD_CHAR_AMUMU => Some(TrayAction::SetCharacter(CharacterKind::Amumu)),
                CMD_CHAR_MISSFORTUNE => Some(TrayAction::SetCharacter(CharacterKind::MissFortune)),
                CMD_CHAR_SAMIRA => Some(TrayAction::SetCharacter(CharacterKind::Samira)),
                CMD_LANG_EN => Some(TrayAction::SetLanguage(Language::En)),
                CMD_LANG_VI => Some(TrayAction::SetLanguage(Language::Vi)),
                CMD_MODE_A => Some(TrayAction::SetModeA),
                CMD_MODE_B => Some(TrayAction::SetModeB),
                CMD_MON_ALL => Some(TrayAction::SelectAllMonitors),
                c if (CMD_MON_TOGGLE_BASE..CMD_MON_TOGGLE_BASE + 16).contains(&c) => {
                    Some(TrayAction::ToggleMonitor((c - CMD_MON_TOGGLE_BASE) as usize))
                }
                c if (CMD_MON_SOLO_BASE..CMD_MON_SOLO_BASE + 16).contains(&c) => {
                    Some(TrayAction::SoloMonitor((c - CMD_MON_SOLO_BASE) as usize))
                }
                CMD_TOGGLE_CLICK_THROUGH => Some(TrayAction::ToggleClickThrough),
                CMD_TOGGLE_TOP => Some(TrayAction::ToggleAlwaysOnTop),
                CMD_SETTINGS => Some(TrayAction::OpenSettings),
                CMD_HELP => Some(TrayAction::OpenHelp),
                CMD_GITHUB => Some(TrayAction::OpenGitHub),
                CMD_EXIT => Some(TrayAction::Exit),
                _ => None,
            }
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.installed {
                let nid = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_UID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if !self.icon.0.is_null() {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

/// Programmatically paint a crisp 32x32 bioluminescent cyan whale silhouette icon.
fn create_whale_tray_icon() -> Result<HICON, String> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    unsafe {
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color_bmp: HBITMAP = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("CreateDIBSection failed: {e}"))?;

        if bits.is_null() {
            let _ = DeleteObject(color_bmp);
            return Err("CreateDIBSection returned null pixel buffer".to_string());
        }

        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (SIZE * SIZE) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let u = (x as f32 + 0.5) / SIZE as f32;
                let v = (y as f32 + 0.5) / SIZE as f32;

                // Soft dark-navy circular badge + bright cyan whale silhouette.
                let dx = u - 0.5;
                let dy = v - 0.5;
                let r = (dx * dx + dy * dy).sqrt();

                let mut bg_a = ((0.48 - r) * 18.0).clamp(0.0, 1.0);
                let mut cr = 8.0_f32;
                let mut cg = 24.0_f32;
                let mut cb = 52.0_f32;

                // Glowing cyan rim ring
                let ring = (1.0 - ((r - 0.43).abs() / 0.045)).clamp(0.0, 1.0);
                cr += ring * 40.0;
                cg += ring * 210.0;
                cb += ring * 245.0;

                // Whale body oval (head right, tapering tail left)
                let body_dx = (u - 0.56) / 0.30;
                let body_dy = (v - 0.50) / (0.17 * (0.45 + 0.75 * ((u - 0.22).clamp(0.0, 0.7))));
                let body = 1.0 - (body_dx * body_dx + body_dy * body_dy).sqrt();

                // Tail fluke on left
                let tail_dx = (u - 0.21) / 0.09;
                let tail_dy = (v - 0.46) / 0.17;
                let tail = 1.0 - (tail_dx * tail_dx + tail_dy * tail_dy).sqrt();

                let whale = body.max(tail * 0.85);
                if whale > 0.0 {
                    let k = (whale * 3.5).clamp(0.0, 1.0);
                    cr = cr * (1.0 - k) + 120.0 * k;
                    cg = cg * (1.0 - k) + 245.0 * k;
                    cb = cb * (1.0 - k) + 255.0 * k;
                    bg_a = bg_a.max(k);
                }

                let a = (bg_a * 255.0).clamp(0.0, 255.0) as u32;
                let r8 = cr.clamp(0.0, 255.0) as u32;
                let g8 = cg.clamp(0.0, 255.0) as u32;
                let b8 = cb.clamp(0.0, 255.0) as u32;
                pixels[(y * SIZE + x) as usize] = (a << 24) | (r8 << 16) | (g8 << 8) | b8;
            }
        }

        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info)
            .map_err(|e| format!("CreateIconIndirect failed: {e}"))?;

        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        Ok(hicon)
    }
}
