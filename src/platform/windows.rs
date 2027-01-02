//! Windows platform integration: DPI awareness, startup registry, fullscreen
//! detection, and memory metrics.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};

use tracing::{debug, warn};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsWindowVisible,
    MessageBoxW, GWL_STYLE, IDYES, MB_ICONINFORMATION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    SW_SHOWNORMAL, WS_CAPTION, WS_MINIMIZE,
};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_URL: &str = "https://github.com/aigoteamvn/holowhale-desktop";

static HELP_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "HoloWhaleDesktop";

/// Convert a Rust string into a NUL-terminated UTF-16 buffer for Win32 APIs.
pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Enable Per-Monitor V2 DPI awareness before any window creation so monitor
/// rectangles and swapchain dimensions always use physical pixels across mixed
/// DPI displays.
pub fn enable_per_monitor_dpi_awareness() {
    unsafe {
        if let Err(err) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
            warn!("Failed to set Per-Monitor V2 DPI awareness: {err}");
        } else {
            debug!("Enabled Per-Monitor V2 DPI awareness");
        }
    }
}

/// Add or remove HoloWhale from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_KEY_PATH);
    let value_name = to_wide(RUN_VALUE_NAME);

    unsafe {
        let mut hkey = HKEY::default();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if status.is_err() {
            return Err(format!("RegOpenKeyExW failed: {:?}", status));
        }

        let result = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve current executable path: {e}"))?;
            let quoted = format!("\"{}\"", exe.display());
            let wide_val = to_wide(&quoted);
            let bytes = std::slice::from_raw_parts(
                wide_val.as_ptr() as *const u8,
                wide_val.len() * std::mem::size_of::<u16>(),
            );
            let st = RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(bytes),
            );
            if st.is_err() {
                Err(format!("RegSetValueExW failed: {:?}", st))
            } else {
                Ok(())
            }
        } else {
            // Deleting a non-existent value is fine.
            let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            Ok(())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

/// Detect whether another application is currently running in exclusive or
/// borderless fullscreen mode. Ignores our own windows, the Windows desktop
/// shell (`Progman`/`WorkerW`), and the taskbar.
pub fn is_fullscreen_app_active(overlay_hwnd: HWND, settings_hwnd: Option<HWND>) -> bool {
    unsafe {
        // Note: QUNS_BUSY (2) is intentionally NOT treated as a fullscreen trigger
        // because Windows sets QUNS_BUSY whenever any full-screen WS_EX_TOPMOST
        // window exists — including HoloWhale's own desktop overlay.
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == overlay_hwnd {
            return false;
        }
        if let Some(sh) = settings_hwnd {
            if fg == sh {
                return false;
            }
        }
        if !IsWindowVisible(fg).as_bool() {
            return false;
        }

        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if (style & WS_MINIMIZE.0) != 0 {
            return false;
        }
        // Standard windowed/maximized desktop apps keep WS_CAPTION; only true
        // borderless fullscreen apps/games/videos strip the window caption bar.
        if (style & WS_CAPTION.0) == WS_CAPTION.0 {
            return false;
        }

        // Ignore Windows desktop & shell windows.
        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(fg, &mut class_buf);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }

        let mut win_rect = RECT::default();
        if GetWindowRect(fg, &mut win_rect).is_err() {
            return false;
        }

        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return false;
        }

        let mr = mi.rcMonitor;
        win_rect.left <= mr.left
            && win_rect.top <= mr.top
            && win_rect.right >= mr.right
            && win_rect.bottom >= mr.bottom
    }
}

/// Release unused startup/shader-compiler pages from the process working set.
/// Windows immediately faults back only the active hot working pages.
pub fn trim_working_set() {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Query current process working-set RAM usage in bytes.
pub fn process_working_set_bytes() -> u64 {
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok()
        {
            counters.WorkingSetSize as u64
        } else {
            0
        }
    }
}

/// Query cumulative CPU time (user + kernel) consumed by this process in seconds.
pub fn process_cpu_time_secs() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    unsafe {
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
        .is_ok()
        {
            let to_secs = |ft: FILETIME| -> f64 {
                let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
                ticks as f64 * 1e-7 // 100ns ticks
            };
            to_secs(kernel) + to_secs(user)
        } else {
            0.0
        }
    }
}

/// Read UTF-16 string from a fixed buffer up to the first NUL terminator.
pub fn utf16_slice_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Open the HoloWhale Desktop GitHub repository (demos, README, releases) in the default browser.
pub fn open_github_page() {
    let verb = to_wide("open");
    let url = to_wide(GITHUB_URL);
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Show a non-blocking native Quick Guide & About dialog displaying the current version,
/// active global hotkeys, usage tips, and a one-click option to open GitHub for demos & updates.
pub fn show_help_about_dialog(
    is_vi: bool,
    hk_hide: String,
    hk_whale: String,
    hk_naut: String,
    hk_amumu: String,
) {
    if HELP_DIALOG_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        fn fmt_hk(s: &str, is_vi: bool) -> &str {
            if s.is_empty() {
                if is_vi { "Tắt" } else { "Disabled" }
            } else {
                s
            }
        }
        let (title_s, body_s) = if is_vi {
            (
                format!("HoloWhale Desktop v{APP_VERSION} — Hướng dẫn & Thông tin"),
                format!(
                    "HoloWhale Desktop v{APP_VERSION}\n\
                     Ứng dụng Overlay Hologram 3D viết bằng Rust + DirectX 12\n\n\
                     ĐỘNG VẬT:\n\
                     • Cá Voi (2D & 3D), Chuồn Chuồn, Đom Đóm, Dế Mèn\n\n\
                     TƯỚNG LOL:\n\
                     • Nautilus, Amumu, Miss Fortune, Samira\n\n\
                     PHÍM TẮT TOÀN HỆ THỐNG (đổi được trong Cài đặt):\n\
                     • Ẩn / Hiện Overlay:  {}\n\
                     • Chuyển Cá Voi:      {}\n\
                     • Chuyển Nautilus:    {}\n\
                     • Chuyển Amumu:       {}\n\n\
                     CÁCH DÙNG:\n\
                     • Nhấn biểu tượng cá voi xanh ở khay hệ thống (gần đồng hồ) để đổi nhân vật, ngôn ngữ (EN/VI), màn hình (1, 2, 3 hoặc Tất cả) hoặc mở Cài đặt.\n\
                     • Chế độ Xuyên chuột cho phép làm việc bình thường phía sau hologram.\n\n\
                     GitHub (Video Demo, README & Bản cập nhật):\n\
                     {GITHUB_URL}\n\n\
                     Mở trang GitHub trên trình duyệt ngay bây giờ?",
                    fmt_hk(&hk_hide, true),
                    fmt_hk(&hk_whale, true),
                    fmt_hk(&hk_naut, true),
                    fmt_hk(&hk_amumu, true),
                ),
            )
        } else {
            (
                format!("HoloWhale Desktop v{APP_VERSION} — Quick Guide & About"),
                format!(
                    "HoloWhale Desktop v{APP_VERSION}\n\
                     Native Rust + DirectX 12 Transparent Desktop Overlay\n\n\
                     ANIMALS:\n\
                     • Whale (2D Side-View & 3D), Dragonfly, Firefly, Cricket\n\n\
                     LOL CHARACTERS:\n\
                     • Nautilus, Amumu, Miss Fortune (Bullet Time), Samira (Style Rank S Inferno Trigger)\n\n\
                     ACTIVE GLOBAL HOTKEYS (change anytime in Settings):\n\
                     • Hide / Show Overlay:  {}\n\
                     • Switch to Whale:      {}\n\
                     • Switch to Nautilus:   {}\n\
                     • Switch to Amumu:      {}\n\n\
                     HOW TO USE:\n\
                     • Click the cyan whale icon in your Windows system tray (near the clock) \
                       to switch characters, language (EN/VI), monitors (1, 2, 3, or All), or open Settings.\n\
                     • Click-Through lets you work normally behind the hologram.\n\
                     • Settings are saved automatically to config.toml next to HoloWhale.exe.\n\n\
                     GitHub (Demos, Full README & Updates):\n\
                     {GITHUB_URL}\n\n\
                     Open the GitHub page in your browser now?",
                    fmt_hk(&hk_hide, false),
                    fmt_hk(&hk_whale, false),
                    fmt_hk(&hk_naut, false),
                    fmt_hk(&hk_amumu, false),
                ),
            )
        };
        let title = to_wide(&title_s);
        let body = to_wide(&body_s);
        let res = unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_YESNO | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
            )
        };
        HELP_DIALOG_OPEN.store(false, Ordering::Release);
        if res == IDYES {
            open_github_page();
        }
    });
}

/// Helper to create a `PWSTR` from a mutable UTF-16 slice.
pub fn as_pwstr(buf: &mut [u16]) -> PWSTR {
    PWSTR(buf.as_mut_ptr())
}
