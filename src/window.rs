//! Transparent borderless Win32 overlay window backed by DirectComposition.
//!
//! # Why DirectComposition + `WS_EX_NOREDIRECTIONBITMAP`?
//! Standard HWND-backed DXGI swapchains on Windows force `DXGI_ALPHA_MODE_IGNORE`
//! (opaque). By creating a `WS_POPUP` window with `WS_EX_NOREDIRECTIONBITMAP`
//! and attaching an `IDCompositionVisual` via `DCompositionCreateDevice`, `wgpu`
//! (DX12 backend) creates a `CreateSwapChainForComposition` swapchain supporting
//! true hardware-accelerated per-pixel premultiplied alpha (`PreMultiplied`).
//!
//! # Click-Through & Non-Intrusive Input
//! - `WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE => MA_NOACTIVATE` ensures the overlay
//!   never steals focus or intercepts keyboard input.
//! - `WS_EX_TOOLWINDOW` hides the overlay from Alt+Tab and the taskbar.
//! - `WS_EX_LAYERED | WS_EX_TRANSPARENT` (when click-through is enabled) causes
//!   Windows' kernel-level hit-testing (`WindowFromPoint`) to pass all mouse
//!   events directly through to underlying applications across processes.
//!   Note: `SetLayeredWindowAttributes` is intentionally NOT called when
//!   `WS_EX_NOREDIRECTIONBITMAP` is set, because DirectComposition supplies the
//!   per-pixel alpha surface directly.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use tracing::{debug, info, warn};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostQuitMessage,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HTTRANSPARENT,
    HWND_NOTOPMOST, HWND_TOPMOST, MA_NOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_DPICHANGED, WM_HOTKEY, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::display::VirtualBounds;
use crate::platform::windows::to_wide;
use crate::settings::parse_hotkey;

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SETTINGS_CHANGED: u32 = WM_APP + 2;
pub const WM_APP_COMMAND: u32 = WM_APP + 3;

pub const HOTKEY_ID_TOGGLE_HIDE: i32 = 1;
pub const HOTKEY_ID_CHAR_WHALE: i32 = 2;
pub const HOTKEY_ID_CHAR_NAUTILUS: i32 = 3;
pub const HOTKEY_ID_CHAR_AMUMU: i32 = 4;

const OVERLAY_CLASS_NAME: &str = "HoloWhaleOverlayClass";

/// Shared atomic flags updated from the Win32 `WndProc` without locks.
#[derive(Default)]
pub struct WindowSignals {
    pub display_changed: AtomicBool,
    pub click_through: AtomicBool,
    pub tray_clicked: AtomicBool,
    pub settings_changed: AtomicBool,
    pub should_quit: AtomicBool,
    /// Bitmask of triggered `WM_HOTKEY` IDs (`1 << id`).
    pub hotkey_mask: AtomicU32,
}

/// Native Win32 transparent overlay + DirectComposition visual tree.
pub struct OverlayWindow {
    hwnd: HWND,
    bounds: VirtualBounds,
    visible: bool,
    always_on_top: bool,
    click_through: bool,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    dcomp_visual: IDCompositionVisual,
    signals: Arc<WindowSignals>,
}

impl OverlayWindow {
    pub fn create(
        bounds: VirtualBounds,
        always_on_top: bool,
        click_through: bool,
    ) -> Result<Self, String> {
        let signals = Arc::new(WindowSignals::default());
        signals.click_through.store(click_through, Ordering::Relaxed);

        let class_name = to_wide(OVERLAY_CLASS_NAME);
        let title = to_wide("HoloWhale Desktop Overlay");

        let hwnd = unsafe {
            let hmodule = GetModuleHandleW(None)
                .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
            let hinstance = HINSTANCE(hmodule.0);

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: hinstance,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            // Ignore ERROR_CLASS_ALREADY_EXISTS if recreated in tests.
            let _ = RegisterClassExW(&wc);

            let mut ex_style =
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if always_on_top {
                ex_style |= WS_EX_TOPMOST;
            }
            if click_through {
                ex_style |= WS_EX_LAYERED | WS_EX_TRANSPARENT;
            }

            let raw_signals = Arc::into_raw(Arc::clone(&signals)) as *const c_void;
            let hwnd = CreateWindowExW(
                ex_style,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                None,
                None,
                hinstance,
                Some(raw_signals),
            )
            .map_err(|e| {
                // Reclaim Arc if creation failed.
                let _ = Arc::from_raw(raw_signals as *const WindowSignals);
                format!("CreateWindowExW failed: {e}")
            })?;

            // Disable Windows 11 rounded corners so no 1px border artifacts appear.
            let corner_pref: u32 = 1; // DWMWCP_DONOTROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner_pref as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            hwnd
        };

        // Initialize DirectComposition visual tree bound to this HWND.
        let (dcomp_device, dcomp_target, dcomp_visual) = unsafe {
            let device: IDCompositionDevice = DCompositionCreateDevice(None)
                .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
            let target = device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
            let visual = device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual failed: {e}"))?;
            target
                .SetRoot(&visual)
                .map_err(|e| format!("IDCompositionTarget::SetRoot failed: {e}"))?;
            device
                .Commit()
                .map_err(|e| format!("IDCompositionDevice::Commit failed: {e}"))?;
            (device, target, visual)
        };

        info!(
            "Created DirectComposition overlay at ({}, {}) {}x{} (topmost={}, click_through={})",
            bounds.x, bounds.y, bounds.width, bounds.height, always_on_top, click_through
        );

        Ok(Self {
            hwnd,
            bounds,
            visible: true,
            always_on_top,
            click_through,
            dcomp_device,
            _dcomp_target: dcomp_target,
            dcomp_visual,
            signals,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn bounds(&self) -> VirtualBounds {
        self.bounds
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn signals(&self) -> &Arc<WindowSignals> {
        &self.signals
    }

    /// Raw `IDCompositionVisual*` pointer for `wgpu::SurfaceTargetUnsafe::CompositionVisual`.
    /// Valid for the entire lifetime of `OverlayWindow` (must outlive `wgpu::Surface`).
    pub fn visual_raw_ptr(&self) -> *mut c_void {
        self.dcomp_visual.as_raw()
    }

    /// Commit pending DirectComposition visual updates (must be called after
    /// `wgpu::Surface::configure` attaches or resizes a swapchain).
    pub fn commit_composition(&self) -> Result<(), String> {
        unsafe {
            self.dcomp_device
                .Commit()
                .map_err(|e| format!("IDCompositionDevice::Commit failed: {e}"))
        }
    }

    /// Translate the compact DirectComposition visual inside the virtual-desktop
    /// overlay HWND using hardware DWM composition (zero window moves, zero flicker).
    pub fn set_visual_offset(&self, x: f32, y: f32) {
        unsafe {
            let _ = self.dcomp_visual.SetOffsetX2(x);
            let _ = self.dcomp_visual.SetOffsetY2(y);
            let _ = self.dcomp_device.Commit();
        }
    }

    /// Reposition and resize the overlay to match updated monitor bounds.
    pub fn set_bounds(&mut self, bounds: VirtualBounds) {
        if self.bounds == bounds {
            return;
        }
        self.bounds = bounds;
        unsafe {
            let insert_after = if self.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                self.hwnd,
                insert_after,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                SWP_NOACTIVATE,
            );
        }
        debug!(
            "Overlay moved/resized to ({}, {}) {}x{}",
            bounds.x, bounds.y, bounds.width, bounds.height
        );
    }

    /// Toggle always-on-top z-order dynamically.
    pub fn set_always_on_top(&mut self, always_on_top: bool) {
        if self.always_on_top == always_on_top {
            return;
        }
        self.always_on_top = always_on_top;
        unsafe {
            let insert_after = if always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                self.hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        debug!("Overlay always_on_top = {always_on_top}");
    }

    /// Toggle OS-level click-through dynamically.
    pub fn set_click_through(&mut self, click_through: bool) {
        if self.click_through == click_through {
            return;
        }
        self.click_through = click_through;
        self.signals.click_through.store(click_through, Ordering::Relaxed);
        unsafe {
            let current = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let mask = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0;
            let updated = if click_through {
                current | mask
            } else {
                current & !mask
            };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, updated as isize);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        debug!("Overlay click_through = {click_through}");
    }

    /// Register (or re-register) global Win32 hotkeys for hide toggle and character switching.
    pub fn register_hotkeys(&self, bindings: &[(i32, &str)]) {
        unsafe {
            for &(id, _) in bindings {
                let _ = UnregisterHotKey(self.hwnd, id);
            }
            for &(id, spec) in bindings {
                if let Some((mods, vk)) = parse_hotkey(spec) {
                    match RegisterHotKey(self.hwnd, id, HOT_KEY_MODIFIERS(mods), vk) {
                        Ok(()) => info!("Registered global hotkey id={id}: {spec}"),
                        Err(err) => warn!(
                            "Could not register global hotkey '{spec}' (id={id}): {err} (may already be in use)"
                        ),
                    }
                }
            }
        }
    }

    /// Show or hide the overlay without activating it.
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        unsafe {
            let _ = ShowWindow(
                self.hwnd,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        debug!("Overlay visible = {visible}");
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            for id in [
                HOTKEY_ID_TOGGLE_HIDE,
                HOTKEY_ID_CHAR_WHALE,
                HOTKEY_ID_CHAR_NAUTILUS,
                HOTKEY_ID_CHAR_AMUMU,
            ] {
                let _ = UnregisterHotKey(self.hwnd, id);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        CREATESTRUCTW, GWLP_USERDATA, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NCCREATE, WM_RBUTTONUP,
    };

    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowSignals;

    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            if !ptr.is_null() && (*ptr).click_through.load(Ordering::Relaxed) {
                LRESULT(HTTRANSPARENT as isize)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if !ptr.is_null() {
                (*ptr).display_changed.store(true, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP || event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                if !ptr.is_null() {
                    (*ptr).tray_clicked.store(true, Ordering::Release);
                }
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as u32;
            if !ptr.is_null() && id < 32 {
                (*ptr).hotkey_mask.fetch_or(1u32 << id, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_APP_SETTINGS_CHANGED => {
            if !ptr.is_null() {
                (*ptr).settings_changed.store(true, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                (*ptr).should_quit.store(true, Ordering::Release);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = Arc::from_raw(ptr);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
