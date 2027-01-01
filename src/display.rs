//! Multi-monitor discovery, virtual-desktop coordinate calculation, DPI scaling
//! awareness, and asymmetric-display swim-corridor mapping.

use std::mem::size_of;

use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use crate::platform::windows::utf16_slice_to_string;

/// Physical monitor descriptor in virtual-screen coordinates (may contain
/// negative `x` or `y` offsets when secondary displays are placed left/above
/// the primary display).
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    pub device_name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi_x: u32,
    pub dpi_y: u32,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn scale_factor(&self) -> f32 {
        (self.dpi_x as f32 / 96.0).max(0.5)
    }

    pub fn display_label(&self, index: usize) -> String {
        let pct = (self.scale_factor() * 100.0).round() as u32;
        let primary_tag = if self.is_primary { ", Primary" } else { "" };
        format!(
            "Monitor {} ({}x{} @ {}%{}) [{}]",
            index + 1,
            self.width,
            self.height,
            pct,
            primary_tag,
            self.device_name
        )
    }
}

/// Bounding rectangle of the overlay in virtual-screen physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl VirtualBounds {
    pub fn aspect(&self) -> f32 {
        self.width.max(1) as f32 / self.height.max(1) as f32
    }
}

/// Normalized visible vertical band `[y_min, y_max]` inside the overlay surface
/// (where `0.0` is top of virtual bounds and `1.0` is bottom) at a horizontal
/// position `x_norm` in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy)]
pub struct VisibleBand {
    pub y_center: f32,
    pub y_half_span: f32,
}

/// Snapshot of connected displays and active overlay target geometry.
#[derive(Debug, Clone)]
pub struct DisplayLayout {
    pub monitors: Vec<MonitorInfo>,
    pub active_monitors: Vec<MonitorInfo>,
    pub bounds: VirtualBounds,
}

impl DisplayLayout {
    /// Enumerate all currently connected Windows displays and compute bounds for
    /// the given monitor selection (`"All"` or a specific `device_name`).
    pub fn detect(selection: &str) -> Self {
        let monitors = enumerate_monitors();
        Self::from_monitors(monitors, selection)
    }

    /// Build a `DisplayLayout` from an explicit list of monitors (also used by
    /// unit/integration tests to verify negative coordinates, mixed DPI, and
    /// monitor disconnect/reconnect scenarios).
    pub fn from_monitors(mut monitors: Vec<MonitorInfo>, selection: &str) -> Self {
        // Sort left-to-right, then top-to-bottom for deterministic display order.
        monitors.sort_by(|a, b| a.x.cmp(&b.x).then(a.y.cmp(&b.y)));

        if monitors.is_empty() {
            let fallback = MonitorInfo {
                device_name: "\\\\.\\DISPLAY1".to_string(),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                dpi_x: 96,
                dpi_y: 96,
                is_primary: true,
            };
            let bounds = VirtualBounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            };
            return Self {
                monitors: vec![fallback.clone()],
                active_monitors: vec![fallback],
                bounds,
            };
        }

        let active_monitors = parse_monitor_selection(&monitors, selection);

        let bounds = compute_union_bounds(&active_monitors);
        Self {
            monitors,
            active_monitors,
            bounds,
        }
    }

    /// Normalized `[u0, v0, u1, v1]` rectangles (in `[0, 1]` UV space) for each
    /// selected monitor inside `self.bounds` (up to 4 monitors). Used by the GPU
    /// composite shader to mask out unselected middle monitors when a user selects
    /// non-adjacent displays (e.g., Monitor 1 + Monitor 3 while skipping Monitor 2).
    pub fn active_rects_normalized(&self) -> ([[f32; 4]; 4], u32) {
        let mut rects = [[0.0_f32; 4]; 4];
        if self.active_monitors.is_empty() || self.active_monitors.len() > 4 {
            return (rects, 0);
        }
        let bx = self.bounds.x as f32;
        let by = self.bounds.y as f32;
        let bw = self.bounds.width.max(1) as f32;
        let bh = self.bounds.height.max(1) as f32;

        for (i, m) in self.active_monitors.iter().enumerate() {
            rects[i] = [
                ((m.x as f32) - bx) / bw,
                ((m.y as f32) - by) / bh,
                ((m.right() as f32) - bx) / bw,
                ((m.bottom() as f32) - by) / bh,
            ];
        }
        (rects, self.active_monitors.len() as u32)
    }

    /// Compute a smooth visible vertical swim band at normalized horizontal
    /// position `x_norm` (`0.0` = left edge of virtual overlay, `1.0` = right).
    ///
    /// When two monitors have different heights (e.g., 2560x1440 beside 1280x720),
    /// this smoothly guides the whale into each monitor's visible vertical area
    /// instead of letting it swim through non-visible dead space in the bounding rect.
    pub fn visible_band_at(&self, x_norm: f32) -> VisibleBand {
        let bx = self.bounds.x as f32;
        let by = self.bounds.y as f32;
        let bw = self.bounds.width.max(1) as f32;
        let bh = self.bounds.height.max(1) as f32;
        let px = bx + x_norm.clamp(0.0, 1.0) * bw;

        // Smoothly weight monitors near `px` over a 180px transition zone across bezels
        // so the whale glides smoothly between mismatched monitor heights.
        let blend_radius = 220.0_f32;
        let mut weight_sum = 0.0_f32;
        let mut center_sum = 0.0_f32;
        let mut half_sum = 0.0_f32;

        for m in &self.active_monitors {
            let left = m.x as f32;
            let right = m.right() as f32;
            let dist = if px < left {
                left - px
            } else if px > right {
                px - right
            } else {
                0.0
            };

            let w = if dist <= 0.0 {
                1.0
            } else if dist < blend_radius {
                let t = 1.0 - dist / blend_radius;
                t * t * (3.0 - 2.0 * t)
            } else {
                0.0
            };

            if w > 0.0 {
                let y0 = ((m.y as f32) - by) / bh;
                let y1 = ((m.bottom() as f32) - by) / bh;
                center_sum += w * 0.5 * (y0 + y1);
                half_sum += w * 0.5 * (y1 - y0);
                weight_sum += w;
            }
        }

        if weight_sum > 0.0 {
            VisibleBand {
                y_center: center_sum / weight_sum,
                y_half_span: (half_sum / weight_sum).max(0.15),
            }
        } else {
            VisibleBand {
                y_center: 0.5,
                y_half_span: 0.5,
            }
        }
    }

    /// Reference height in pixels used to keep the whale's apparent size
    /// balanced across both single-monitor and multi-monitor layouts.
    pub fn reference_height_px(&self) -> f32 {
        let min_h = self
            .active_monitors
            .iter()
            .map(|m| m.height)
            .min()
            .unwrap_or(self.bounds.height);
        // Balance between shortest active monitor and virtual height so the whale
        // never overflows the smaller monitor while still looking majestic on the larger one.
        ((min_h as f32) * 0.72 + (self.bounds.height as f32) * 0.28).max(360.0)
    }
}

/// Parse a monitor selection string supporting:
/// - `"All"` (or empty): every connected monitor
/// - Single 1-based index (`"1"`, `"2"`, `"3"`) or device name (`"\\\\.\\DISPLAY2"`)
/// - Comma-separated subsets (`"1,2"`, `"2,3"`, `"1,3"`, `"1,2,3"`, or device names)
///
/// Falls back gracefully to all connected monitors if no selected monitor is present.
pub fn parse_monitor_selection(monitors: &[MonitorInfo], selection: &str) -> Vec<MonitorInfo> {
    let trimmed = selection.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("All") {
        return monitors.to_vec();
    }

    let mut chosen_indices = vec![false; monitors.len()];
    for raw_tok in trimmed.split(',') {
        let tok = raw_tok.trim();
        if tok.is_empty() {
            continue;
        }
        if tok.eq_ignore_ascii_case("All") {
            return monitors.to_vec();
        }
        if let Ok(one_based) = tok.parse::<usize>() {
            if one_based >= 1 && one_based <= monitors.len() {
                chosen_indices[one_based - 1] = true;
            }
            continue;
        }
        for (i, m) in monitors.iter().enumerate() {
            if m.device_name.eq_ignore_ascii_case(tok) {
                chosen_indices[i] = true;
            }
        }
    }

    let matched: Vec<MonitorInfo> = monitors
        .iter()
        .enumerate()
        .filter(|(i, _)| chosen_indices[*i])
        .map(|(_, m)| m.clone())
        .collect();

    if matched.is_empty() {
        monitors.to_vec()
    } else {
        matched
    }
}

/// Return true if monitor at sorted 0-based `index` is active under `selection`.
pub fn is_monitor_selected(monitors: &[MonitorInfo], index: usize, selection: &str) -> bool {
    let Some(target) = monitors.get(index) else {
        return false;
    };
    let active = parse_monitor_selection(monitors, selection);
    active
        .iter()
        .any(|m| m.device_name.eq_ignore_ascii_case(&target.device_name))
}

/// Format a boolean slice of selected monitors into a normalized `monitor_selection`
/// string (`"All"` if every monitor is selected or none are; otherwise comma-separated
/// device names).
pub fn format_monitor_selection(monitors: &[MonitorInfo], selected: &[bool]) -> String {
    if monitors.is_empty() {
        return "All".to_string();
    }
    let names: Vec<&str> = monitors
        .iter()
        .enumerate()
        .filter(|(i, _)| *selected.get(*i).unwrap_or(&false))
        .map(|(_, m)| m.device_name.as_str())
        .collect();

    if names.is_empty() || names.len() == monitors.len() {
        "All".to_string()
    } else {
        names.join(",")
    }
}

/// Toggle monitor `index` on/off in `current` selection while guaranteeing at
/// least one monitor remains active.
pub fn toggle_monitor_in_selection(
    monitors: &[MonitorInfo],
    index: usize,
    current: &str,
) -> String {
    if monitors.len() <= 1 || index >= monitors.len() {
        return "All".to_string();
    }
    let mut flags: Vec<bool> = (0..monitors.len())
        .map(|i| is_monitor_selected(monitors, i, current))
        .collect();

    let count_on = flags.iter().filter(|&&v| v).count();
    if flags[index] && count_on <= 1 {
        // Never allow zero monitors to be selected.
        return format_monitor_selection(monitors, &flags);
    }
    flags[index] = !flags[index];
    format_monitor_selection(monitors, &flags)
}

/// Compute the tight union rectangle spanning `monitors` (supporting negative
/// virtual coordinates).
pub fn compute_union_bounds(monitors: &[MonitorInfo]) -> VirtualBounds {
    let min_x = monitors.iter().map(|m| m.x).min().unwrap_or(0);
    let min_y = monitors.iter().map(|m| m.y).min().unwrap_or(0);
    let max_x = monitors.iter().map(|m| m.right()).max().unwrap_or(1920);
    let max_y = monitors.iter().map(|m| m.bottom()).max().unwrap_or(1080);

    VirtualBounds {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(1),
        height: (max_y - min_y).max(1),
    }
}

/// Enumerate all active Windows display monitors via Win32 `EnumDisplayMonitors`.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    unsafe {
        let lparam = LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize);
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(enum_monitor_proc), lparam);
    }
    monitors
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let out = &mut *(lparam.0 as *mut Vec<MonitorInfo>);

    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !GetMonitorInfoW(hmonitor, &mut info as *mut MONITORINFOEXW as *mut _).as_bool() {
        return BOOL(1);
    }

    let r = info.monitorInfo.rcMonitor;
    let width = (r.right - r.left).max(1);
    let height = (r.bottom - r.top).max(1);
    let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
    let device_name = utf16_slice_to_string(&info.szDevice);

    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let _ = GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);

    out.push(MonitorInfo {
        device_name,
        x: r.left,
        y: r.top,
        width,
        height,
        dpi_x: dpi_x.max(48),
        dpi_y: dpi_y.max(48),
        is_primary,
    });

    BOOL(1)
}
