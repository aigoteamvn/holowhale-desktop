//! Main application coordinator: event-driven Win32 loop (zero busy-wait),
//! display hot-plug handling, fullscreen auto-pause, tray & settings wiring.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tracing::{error, info, warn};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG,
    MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};

use crate::animation::amumu::{AmumuController, AMUMU_TILE_H, AMUMU_TILE_W};
use crate::animation::creatures::{CreatureController, CreatureKind, CREATURE_TILE_H, CREATURE_TILE_W};
use crate::animation::lol_adc::{AdcController, AdcKind, ADC_TILE_H, ADC_TILE_W};
use crate::animation::nautilus::{NautilusController, NAUTILUS_TILE_H, NAUTILUS_TILE_W};
use crate::animation::swimming::{compute_tile_size, SwimmingController};
use crate::display::{toggle_monitor_in_selection, DisplayLayout};
use crate::platform::windows::{
    is_fullscreen_app_active, open_github_page, process_cpu_time_secs, process_working_set_bytes,
    set_start_with_windows, show_help_about_dialog, trim_working_set,
};
use crate::renderer::Renderer;
use crate::settings::{AnimationMode, CharacterKind, Language, Settings, SettingsWindow};
use crate::tray::{TrayAction, TrayIcon};
use crate::window::{
    OverlayWindow, HOTKEY_ID_CHAR_AMUMU, HOTKEY_ID_CHAR_NAUTILUS, HOTKEY_ID_CHAR_WHALE,
    HOTKEY_ID_TOGGLE_HIDE,
};

/// Runtime options passed from CLI arguments.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub config_path: PathBuf,
    pub character_override: Option<CharacterKind>,
    pub mode_override: Option<AnimationMode>,
    pub monitor_override: Option<String>,
    pub run_duration_secs: Option<f64>,
    pub report_stats: bool,
    pub open_settings_on_start: bool,
}

/// Measured runtime telemetry returned when `report_stats` is enabled.
#[derive(Debug, Clone, Default)]
pub struct RuntimeStats {
    pub frames_rendered: u64,
    pub elapsed_secs: f64,
    pub cpu_percent: f64,
    pub avg_frame_ms: f64,
    pub p95_frame_ms: f64,
    pub p99_frame_ms: f64,
    pub initial_ram_mb: f64,
    pub final_ram_mb: f64,
    pub peak_ram_mb: f64,
}

/// Active desktop application state.
///
/// Field drop order is significant: `renderer` and `tray` MUST be dropped
/// before `window` so `wgpu::Surface` is released while `IDCompositionVisual`
/// and `HWND` are still valid.
pub struct App {
    renderer: Renderer,
    tray: TrayIcon,
    settings_window: SettingsWindow,
    window: OverlayWindow,
    settings: Settings,
    config_path: PathBuf,
    layout: DisplayLayout,
    swimming: SwimmingController,
    nautilus: NautilusController,
    amumu: AmumuController,
    creature: CreatureController,
    adc: AdcController,
    user_paused: bool,
    fullscreen_paused: bool,
    trim_countdown: u8,
}

impl App {
    pub fn initialize(opts: &RunOptions) -> Result<Self, String> {
        let mut settings = Settings::load(&opts.config_path);
        if let Some(ch) = opts.character_override {
            settings.character = ch;
        }
        if let Some(m) = opts.mode_override {
            settings.animation_mode = m;
        }
        if let Some(ref mon) = opts.monitor_override {
            settings.monitor_selection = mon.clone();
        }
        settings.sanitize();

        let layout = DisplayLayout::detect(&settings.monitor_selection);
        info!(
            "Detected {} monitor(s); virtual overlay target = ({}, {}) {}x{}",
            layout.monitors.len(),
            layout.bounds.x,
            layout.bounds.y,
            layout.bounds.width,
            layout.bounds.height
        );

        let window = OverlayWindow::create(
            layout.bounds,
            settings.always_on_top,
            settings.click_through,
        )?;
        register_app_hotkeys(&window, &settings);

        let (tile_w, tile_h) = active_tile_size(&layout, &settings);
        let mut renderer = unsafe {
            Renderer::new_for_visual(
                window.visual_raw_ptr(),
                tile_w,
                tile_h,
                settings.animation_mode,
                settings.particle_density,
            )?
        };
        let (rects, rect_count) = layout.active_rects_normalized();
        renderer.set_active_monitor_rects(rects, rect_count);
        window.commit_composition()?;
        trim_working_set();

        let tray = TrayIcon::create(window.hwnd())?;
        let mut settings_window = SettingsWindow::new(settings.clone());
        if opts.open_settings_on_start {
            settings_window.open(window.hwnd(), &settings, &layout.monitors);
        }

        Ok(Self {
            renderer,
            tray,
            settings_window,
            window,
            settings,
            config_path: opts.config_path.clone(),
            layout,
            swimming: SwimmingController::new(),
            nautilus: NautilusController::new(),
            amumu: AmumuController::new(),
            creature: CreatureController::new(CreatureKind::Dragonfly),
            adc: AdcController::new(AdcKind::MissFortune),
            user_paused: false,
            fullscreen_paused: false,
            trim_countdown: 5,
        })
    }

    /// Update live settings without persisting to disk (used by benchmark harness).
    pub fn apply_runtime_settings(&mut self, updated: Settings) {
        self.apply_settings(updated, false);
    }

    /// Programmatically pause or resume animation (used for idle CPU verification).
    pub fn set_user_paused(&mut self, paused: bool) {
        self.user_paused = paused;
    }

    /// Run the event-driven Win32 render loop until exit (or optional duration).
    pub fn run(&mut self, duration_limit: Option<f64>) -> RuntimeStats {
        let start = Instant::now();
        let cpu_start = process_cpu_time_secs();
        let logical_cpus = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0);
        let mut last_tick = start;
        let mut last_fullscreen_check = start;
        let mut next_frame_at = start;

        let initial_ram_mb = process_working_set_bytes() as f64 / (1024.0 * 1024.0);
        let mut peak_ram_mb = initial_ram_mb;
        let mut frame_times_ms: Vec<f64> = Vec::with_capacity(512);
        let mut frames_rendered = 0u64;

        'main: loop {
            if let Some(limit) = duration_limit {
                if start.elapsed().as_secs_f64() >= limit {
                    break 'main;
                }
            }

            // 1. Drain all queued Win32 messages immediately.
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break 'main;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            // 2. Process lock-free signals posted by WndProc.
            if self.window.signals().should_quit.load(Ordering::Acquire) {
                break 'main;
            }
            if self
                .window
                .signals()
                .display_changed
                .swap(false, Ordering::AcqRel)
            {
                self.handle_display_change();
            }
            if self
                .window
                .signals()
                .settings_changed
                .swap(false, Ordering::AcqRel)
            {
                let updated = self.settings_window.latest_settings();
                self.apply_settings(updated, true);
            }
            let hk_mask = self
                .window
                .signals()
                .hotkey_mask
                .swap(0, Ordering::AcqRel);
            if hk_mask != 0 {
                if hk_mask & (1u32 << HOTKEY_ID_TOGGLE_HIDE) != 0 {
                    self.handle_tray_action(TrayAction::ToggleVisible);
                }
                if hk_mask & (1u32 << HOTKEY_ID_CHAR_WHALE) != 0 {
                    self.handle_tray_action(TrayAction::SetCharacter(CharacterKind::Whale));
                }
                if hk_mask & (1u32 << HOTKEY_ID_CHAR_NAUTILUS) != 0 {
                    self.handle_tray_action(TrayAction::SetCharacter(CharacterKind::Nautilus));
                }
                if hk_mask & (1u32 << HOTKEY_ID_CHAR_AMUMU) != 0 {
                    self.handle_tray_action(TrayAction::SetCharacter(CharacterKind::Amumu));
                }
            }
            if self
                .window
                .signals()
                .tray_clicked
                .swap(false, Ordering::AcqRel)
            {
                if let Some(action) = self.tray.show_context_menu(
                    &self.settings,
                    &self.layout.monitors,
                    self.window.is_visible(),
                    self.user_paused,
                ) {
                    if self.handle_tray_action(action) {
                        break 'main;
                    }
                }
            }

            // 3. Periodic fullscreen application check (1 Hz).
            let now = Instant::now();
            if self.settings.pause_on_fullscreen
                && now.duration_since(last_fullscreen_check) >= Duration::from_secs(1)
            {
                last_fullscreen_check = now;
                let fs_active =
                    is_fullscreen_app_active(self.window.hwnd(), self.settings_window.hwnd());
                if fs_active != self.fullscreen_paused {
                    self.fullscreen_paused = fs_active;
                    info!(
                        "Fullscreen auto-pause {}",
                        if fs_active { "engaged" } else { "resumed" }
                    );
                }
            } else if !self.settings.pause_on_fullscreen {
                self.fullscreen_paused = false;
            }

            // 4. Determine whether rendering should suspend completely.
            let rendering_suspended =
                !self.window.is_visible() || self.user_paused || self.fullscreen_paused;

            if rendering_suspended {
                last_tick = now;
                // Wait cleanly on OS events with zero busy-spinning.
                let wait_ms = if self.settings.pause_on_fullscreen && self.window.is_visible() {
                    1000
                } else if let Some(limit) = duration_limit {
                    let rem = (limit - start.elapsed().as_secs_f64()).max(0.0);
                    (rem * 1000.0).min(1000.0) as u32
                } else {
                    INFINITE
                };
                unsafe {
                    let _ = MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                next_frame_at = Instant::now();
                continue;
            }

            // 5. Render frame when frame deadline has arrived.
            let frame_interval = Duration::from_secs_f64(1.0 / self.settings.frame_rate as f64);
            if now >= next_frame_at {
                let dt = now.duration_since(last_tick).as_secs_f32();
                last_tick = now;

                let frame_start = Instant::now();
                let render_res = match self.settings.character {
                    CharacterKind::Whale => {
                        let pose = self.swimming.update(dt, &self.settings, &self.layout);
                        if self.renderer.size() != pose.tile_size {
                            self.renderer.resize(pose.tile_size.0, pose.tile_size.1);
                        }
                        self.renderer
                            .render_frame(&pose, &self.settings)
                            .map(|()| pose.tile_offset)
                    }
                    CharacterKind::Nautilus => {
                        let pose = self.nautilus.update(dt, &self.settings, &self.layout);
                        if self.renderer.size() != pose.tile_size {
                            self.renderer.resize(pose.tile_size.0, pose.tile_size.1);
                        }
                        self.renderer
                            .render_nautilus_frame(&pose, &self.settings)
                            .map(|()| pose.tile_offset)
                    }
                    CharacterKind::Amumu => {
                        let pose = self.amumu.update(dt, &self.settings, &self.layout);
                        if self.renderer.size() != pose.tile_size {
                            self.renderer.resize(pose.tile_size.0, pose.tile_size.1);
                        }
                        self.renderer
                            .render_amumu_frame(&pose, &self.settings)
                            .map(|()| pose.tile_offset)
                    }
                    CharacterKind::Dragonfly | CharacterKind::Firefly | CharacterKind::Cricket => {
                        let ck = match self.settings.character {
                            CharacterKind::Dragonfly => CreatureKind::Dragonfly,
                            CharacterKind::Firefly => CreatureKind::Firefly,
                            _ => CreatureKind::Cricket,
                        };
                        self.creature.set_kind(ck);
                        let pose = self.creature.update(dt, &self.settings, &self.layout);
                        if self.renderer.size() != pose.tile_size {
                            self.renderer.resize(pose.tile_size.0, pose.tile_size.1);
                        }
                        self.renderer
                            .render_creature_frame(&pose, &self.settings)
                            .map(|()| pose.tile_offset)
                    }
                    CharacterKind::MissFortune | CharacterKind::Samira => {
                        let ak = if self.settings.character == CharacterKind::MissFortune {
                            AdcKind::MissFortune
                        } else {
                            AdcKind::Samira
                        };
                        self.adc.set_kind(ak);
                        let pose = self.adc.update(dt, &self.settings, &self.layout);
                        if self.renderer.size() != pose.tile_size {
                            self.renderer.resize(pose.tile_size.0, pose.tile_size.1);
                        }
                        self.renderer
                            .render_adc_frame(&pose, &self.settings)
                            .map(|()| pose.tile_offset)
                    }
                };
                match render_res {
                    Err(err) => error!("Render error: {err}"),
                    Ok((ox, oy)) => {
                        self.window.set_visual_offset(ox, oy);
                        let elapsed_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
                        frames_rendered += 1;
                        // Reclaim one-time DX12 PSO compiler & buffer swap pages right after warmup/switch
                        if self.trim_countdown > 0 {
                            self.trim_countdown -= 1;
                            if self.trim_countdown == 0 {
                                trim_working_set();
                            }
                        }
                        if frame_times_ms.len() < 10_000 {
                            frame_times_ms.push(elapsed_ms);
                        }
                        if frames_rendered % 30 == 0 {
                            let mb = process_working_set_bytes() as f64 / (1024.0 * 1024.0);
                            if mb > peak_ram_mb {
                                peak_ram_mb = mb;
                            }
                        }
                    }
                }

                // Schedule next frame without accumulating drift.
                next_frame_at += frame_interval;
                if next_frame_at < Instant::now() {
                    next_frame_at = Instant::now() + frame_interval;
                }
            }

            // 6. Sleep cleanly until next frame deadline or any Win32 input/message.
            let wait_dur = next_frame_at.saturating_duration_since(Instant::now());
            let mut wait_ms = wait_dur.as_millis().min(50) as u32;
            if let Some(limit) = duration_limit {
                let rem_ms = ((limit - start.elapsed().as_secs_f64()).max(0.0) * 1000.0) as u32;
                wait_ms = wait_ms.min(rem_ms);
            }
            if wait_ms > 0 {
                unsafe {
                    let _ = MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }

        let final_ram_mb = process_working_set_bytes() as f64 / (1024.0 * 1024.0);
        peak_ram_mb = peak_ram_mb.max(final_ram_mb);

        let (avg_ms, p95_ms, p99_ms) = if frame_times_ms.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let sum: f64 = frame_times_ms.iter().sum();
            let avg = sum / frame_times_ms.len() as f64;
            frame_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p95 = frame_times_ms[((frame_times_ms.len() - 1) * 95) / 100];
            let p99 = frame_times_ms[((frame_times_ms.len() - 1) * 99) / 100];
            (avg, p95, p99)
        };

        let elapsed_secs = start.elapsed().as_secs_f64().max(0.001);
        let cpu_delta = (process_cpu_time_secs() - cpu_start).max(0.0);
        let cpu_percent = (cpu_delta / (elapsed_secs * logical_cpus)) * 100.0;

        RuntimeStats {
            frames_rendered,
            elapsed_secs,
            cpu_percent,
            avg_frame_ms: avg_ms,
            p95_frame_ms: p95_ms,
            p99_frame_ms: p99_ms,
            initial_ram_mb,
            final_ram_mb,
            peak_ram_mb,
        }
    }

    fn handle_display_change(&mut self) {
        let new_layout = DisplayLayout::detect(&self.settings.monitor_selection);
        info!(
            "Display configuration changed: {} monitor(s), bounds=({}, {}) {}x{}",
            new_layout.monitors.len(),
            new_layout.bounds.x,
            new_layout.bounds.y,
            new_layout.bounds.width,
            new_layout.bounds.height
        );
        self.layout = new_layout;
        self.window.set_bounds(self.layout.bounds);
        let (tile_w, tile_h) = active_tile_size(&self.layout, &self.settings);
        self.renderer.resize(tile_w, tile_h);
        let (rects, rect_count) = self.layout.active_rects_normalized();
        self.renderer.set_active_monitor_rects(rects, rect_count);
        if let Err(err) = self.window.commit_composition() {
            warn!("Failed to commit DirectComposition after display change: {err}");
        }
        trim_working_set();
    }

    fn handle_tray_action(&mut self, action: TrayAction) -> bool {
        match action {
            TrayAction::ToggleVisible => {
                let next = !self.window.is_visible();
                self.window.set_visible(next);
                if !next {
                    trim_working_set();
                }
            }
            TrayAction::TogglePause => {
                self.user_paused = !self.user_paused;
                info!("User animation paused = {}", self.user_paused);
                if self.user_paused {
                    trim_working_set();
                }
            }
            TrayAction::SetCharacter(kind) => {
                let mut s = self.settings.clone();
                s.character = kind;
                self.apply_settings(s, true);
            }
            TrayAction::SetLanguage(lang) => {
                let mut s = self.settings.clone();
                s.language = lang;
                self.apply_settings(s, true);
            }
            TrayAction::SetModeA => {
                let mut s = self.settings.clone();
                s.animation_mode = AnimationMode::ModeA;
                self.apply_settings(s, true);
            }
            TrayAction::SetModeB => {
                let mut s = self.settings.clone();
                s.animation_mode = AnimationMode::ModeB;
                self.apply_settings(s, true);
            }
            TrayAction::SelectAllMonitors => {
                let mut s = self.settings.clone();
                s.monitor_selection = "All".to_string();
                self.apply_settings(s, true);
            }
            TrayAction::ToggleMonitor(idx) => {
                let updated_sel = toggle_monitor_in_selection(
                    &self.layout.monitors,
                    idx,
                    &self.settings.monitor_selection,
                );
                let mut s = self.settings.clone();
                s.monitor_selection = updated_sel;
                self.apply_settings(s, true);
            }
            TrayAction::SoloMonitor(idx) => {
                if let Some(m) = self.layout.monitors.get(idx) {
                    let mut s = self.settings.clone();
                    s.monitor_selection = m.device_name.clone();
                    self.apply_settings(s, true);
                }
            }
            TrayAction::ToggleClickThrough => {
                let mut s = self.settings.clone();
                s.click_through = !s.click_through;
                self.apply_settings(s, true);
            }
            TrayAction::ToggleAlwaysOnTop => {
                let mut s = self.settings.clone();
                s.always_on_top = !s.always_on_top;
                self.apply_settings(s, true);
            }
            TrayAction::OpenSettings => {
                self.layout = DisplayLayout::detect(&self.settings.monitor_selection);
                self.settings_window
                    .open(self.window.hwnd(), &self.settings, &self.layout.monitors);
            }
            TrayAction::OpenHelp => {
                show_help_about_dialog(
                    self.settings.language == Language::Vi,
                    self.settings.hotkey_toggle_hide.clone(),
                    self.settings.hotkey_char_whale.clone(),
                    self.settings.hotkey_char_nautilus.clone(),
                    self.settings.hotkey_char_amumu.clone(),
                );
            }
            TrayAction::OpenGitHub => {
                open_github_page();
            }
            TrayAction::Exit => return true,
        }
        false
    }

    fn apply_settings(&mut self, mut updated: Settings, persist: bool) {
        updated.sanitize();

        let monitor_changed = updated.monitor_selection != self.settings.monitor_selection;
        let startup_changed = updated.start_with_windows != self.settings.start_with_windows;
        let scale_changed = updated.whale_scale != self.settings.whale_scale;
        let char_changed = updated.character != self.settings.character;
        let hotkeys_changed = updated.hotkey_toggle_hide != self.settings.hotkey_toggle_hide
            || updated.hotkey_char_whale != self.settings.hotkey_char_whale
            || updated.hotkey_char_nautilus != self.settings.hotkey_char_nautilus
            || updated.hotkey_char_amumu != self.settings.hotkey_char_amumu;

        self.window.set_always_on_top(updated.always_on_top);
        self.window.set_click_through(updated.click_through);
        self.renderer
            .set_mode_and_density(updated.animation_mode, updated.particle_density);

        if startup_changed {
            if let Err(err) = set_start_with_windows(updated.start_with_windows) {
                warn!("Failed to update Windows startup registry: {err}");
            }
        }

        self.settings = updated;
        self.settings_window.sync_external(&self.settings);
        if hotkeys_changed {
            register_app_hotkeys(&self.window, &self.settings);
        }

        if monitor_changed {
            self.handle_display_change();
        } else if scale_changed || char_changed {
            let (tile_w, tile_h) = active_tile_size(&self.layout, &self.settings);
            self.renderer.resize(tile_w, tile_h);
            let _ = self.window.commit_composition();
            self.trim_countdown = 5;
            trim_working_set();
        }

        if persist {
            if let Err(err) = self.settings.save(&self.config_path) {
                warn!("Failed to save config.toml: {err}");
            }
        }
    }
}

fn register_app_hotkeys(window: &OverlayWindow, settings: &Settings) {
    window.register_hotkeys(&[
        (HOTKEY_ID_TOGGLE_HIDE, settings.hotkey_toggle_hide.as_str()),
        (HOTKEY_ID_CHAR_WHALE, settings.hotkey_char_whale.as_str()),
        (HOTKEY_ID_CHAR_NAUTILUS, settings.hotkey_char_nautilus.as_str()),
        (HOTKEY_ID_CHAR_AMUMU, settings.hotkey_char_amumu.as_str()),
    ]);
}

fn active_tile_size(layout: &DisplayLayout, settings: &Settings) -> (u32, u32) {
    match settings.character {
        CharacterKind::Whale => compute_tile_size(layout, settings.whale_scale),
        CharacterKind::Nautilus => (
            NAUTILUS_TILE_W.min(layout.bounds.width.max(64) as u32),
            NAUTILUS_TILE_H.min(layout.bounds.height.max(64) as u32),
        ),
        CharacterKind::Amumu => (
            AMUMU_TILE_W.min(layout.bounds.width.max(64) as u32),
            AMUMU_TILE_H.min(layout.bounds.height.max(64) as u32),
        ),
        CharacterKind::Dragonfly | CharacterKind::Firefly | CharacterKind::Cricket => (
            CREATURE_TILE_W.min(layout.bounds.width.max(64) as u32),
            CREATURE_TILE_H.min(layout.bounds.height.max(64) as u32),
        ),
        CharacterKind::MissFortune | CharacterKind::Samira => (
            ADC_TILE_W.min(layout.bounds.width.max(64) as u32),
            ADC_TILE_H.min(layout.bounds.height.max(64) as u32),
        ),
    }
}
