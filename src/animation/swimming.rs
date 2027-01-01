//! Swimming trajectory and organic body-motion controller for Mode A (2D side-view)
//! and Mode B (3D holographic swimming with smooth orientation transitions).
//!
//! Renders the whale inside a compact DirectComposition visual tile (typically
//! 9x–16x fewer pixels than a full multi-monitor virtual desktop) and smoothly
//! translates the tile across monitors via hardware DWM visual offsets.

use std::f32::consts::TAU;

use glam::{Mat4, Quat, Vec3};

use crate::display::DisplayLayout;
use crate::settings::{AnimationMode, Settings};

/// Compute the compact swapchain tile dimensions `(width, height)` that comfortably
/// contain the whale, its fins, and its luminous wake trail at the given scale
/// without allocating a full-desktop swapchain.
pub fn compute_tile_size(layout: &DisplayLayout, whale_scale_pct: u32) -> (u32, u32) {
    let scale = (whale_scale_pct as f32 / 100.0).clamp(0.3, 1.5);
    let ref_h = layout.reference_height_px();
    let virt_w = layout.bounds.width.max(320) as f32;
    let virt_h = layout.bounds.height.max(240) as f32;

    let whale_h_px = ref_h * 0.42 * scale;
    let raw_w = (whale_h_px * 2.15).clamp(576.0, 1280.0).min(virt_w);
    let raw_h = (whale_h_px * 1.08).clamp(320.0, 640.0).min(virt_h);

    // Round up to 32px alignment for clean GPU tiling and quarter-res bloom.
    let align32 = |v: f32, max_v: u32| -> u32 { (((v.ceil() as u32) + 31) & !31).min(max_v).max(64) };
    (
        align32(raw_w, layout.bounds.width.max(64) as u32),
        align32(raw_h, layout.bounds.height.max(64) as u32),
    )
}

/// Snapshot of the whale's instantaneous local transform, tile offset, and
/// organic motion phases.
#[derive(Debug, Clone, Copy)]
pub struct WhalePose {
    /// Elapsed simulation time in seconds.
    pub time: f32,
    /// Travelling body/tail undulation phase in radians.
    pub swim_phase: f32,
    /// Pectoral flipper stroke phase in radians.
    pub fin_phase: f32,
    /// Normalized horizontal progress in `[0.0, 1.0]` across the virtual desktop.
    pub screen_x_norm: f32,
    /// Normalized vertical position in `[0.0, 1.0]` inside the virtual desktop.
    pub screen_y_norm: f32,
    /// Compact GPU visual tile dimensions in physical pixels.
    pub tile_size: (u32, u32),
    /// DirectComposition visual `(offset_x, offset_y)` in pixels inside the overlay HWND.
    pub tile_offset: (f32, f32),
    /// Normalized tile rect `[u0, v0, uw, vh]` inside virtual desktop bounds (for monitor masking).
    pub tile_rect_norm: [f32; 4],
    /// Local model matrix inside the tile camera space.
    pub model_matrix: Mat4,
    /// World-space forward unit vector.
    pub forward_dir: Vec3,
    /// Uniform scale factor applied to the whale inside the tile.
    pub scale: f32,
    /// Current forward speed in world units per second.
    pub speed_world: f32,
}

/// Stateful swimming controller that advances smoothly across frames without
/// allocating memory.
pub struct SwimmingController {
    time: f32,
    swim_phase: f32,
    fin_phase: f32,
    /// Continuous horizontal progress for Mode A (wraps seamlessly off-screen).
    mode_a_x: f32,
    /// Smoothed vertical center for Mode A across mismatched monitor heights.
    mode_a_y: f32,
    /// Continuous parametric angle for Mode B's 3D sweeping ocean path.
    mode_b_u: f32,
    /// Smoothed 3D orientation quaternion for Mode B.
    mode_b_rot: Quat,
    /// Smoothed normalized screen position + depth `(x_norm, y_norm, z_depth)` for Mode B.
    mode_b_screen: Vec3,
    initialized_b: bool,
}

impl Default for SwimmingController {
    fn default() -> Self {
        Self::new()
    }
}

impl SwimmingController {
    pub fn new() -> Self {
        Self {
            time: 0.0,
            swim_phase: 0.0,
            fin_phase: 0.0,
            // Start cleanly visible on the left-center of Monitor 1 on launch.
            mode_a_x: 0.28,
            mode_a_y: 0.42,
            mode_b_u: 0.35,
            mode_b_rot: Quat::IDENTITY,
            mode_b_screen: Vec3::new(0.5, 0.45, 0.0),
            initialized_b: false,
        }
    }

    /// Set a deterministic timeline position (used by `--screenshot` capture).
    pub fn set_snapshot_state(&mut self, mode: AnimationMode, layout: &DisplayLayout) {
        self.time = 6.4;
        self.swim_phase = 2.1;
        self.fin_phase = 1.2;
        match mode {
            AnimationMode::ModeA => {
                self.mode_a_x = 0.50;
                self.mode_a_y = layout.visible_band_at(0.50).y_center;
            }
            AnimationMode::ModeB => {
                self.mode_b_u = 0.28;
                self.initialized_b = false;
            }
        }
    }

    /// Advance animation by `dt` seconds and return the updated `WhalePose`.
    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> WhalePose {
        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.35 + (settings.animation_speed as f32 - 1.0) * 0.16;
        let tile_size = compute_tile_size(layout, settings.whale_scale);

        self.time += dt * speed_factor;
        self.swim_phase = (self.swim_phase + dt * speed_factor * 3.1) % TAU;
        self.fin_phase = (self.fin_phase + dt * speed_factor * 1.9) % TAU;

        match settings.animation_mode {
            AnimationMode::ModeA => self.update_mode_a(dt, speed_factor, tile_size, layout),
            AnimationMode::ModeB => self.update_mode_b(dt, speed_factor, tile_size, layout),
        }
    }

    fn update_mode_a(
        &mut self,
        dt: f32,
        speed_factor: f32,
        tile_size: (u32, u32),
        layout: &DisplayLayout,
    ) -> WhalePose {
        let virt_w = layout.bounds.width.max(1) as f32;
        let virt_h = layout.bounds.height.max(1) as f32;
        let tile_w = tile_size.0 as f32;
        let tile_h = tile_size.1 as f32;
        let tile_aspect = tile_w / tile_h.max(1.0);

        // Wrap only once the entire tile (whale + trailing wake) clears the screen edge.
        let margin_norm = (tile_w * 0.72) / virt_w;
        let px_per_sec = 175.0 * speed_factor;
        let dx_norm = (px_per_sec * dt) / virt_w;

        self.mode_a_x += dx_norm;
        if self.mode_a_x > 1.0 + margin_norm {
            self.mode_a_x = -margin_norm;
        }

        let band = layout.visible_band_at(self.mode_a_x);
        let gentle_bob = (self.time * 0.65).sin() * (band.y_half_span * 0.24);
        let target_y = (band.y_center + gentle_bob).clamp(0.16, 0.84);
        let lerp_alpha = 1.0 - (-dt * 3.2).exp();
        self.mode_a_y += (target_y - self.mode_a_y) * lerp_alpha;

        // Place whale slightly right of tile center (+0.34*aspect) so the full trailing
        // particle wake fits comfortably to the left inside the compact tile.
        let anchor_u = 0.67_f32;
        let tile_x = self.mode_a_x * virt_w - tile_w * anchor_u;
        let tile_y = self.mode_a_y * virt_h - tile_h * 0.50;

        let local_x = (anchor_u * 2.0 - 1.0) * tile_aspect;
        let local_scale = 0.62_f32;

        let pitch = ((self.mode_a_y - target_y) * 2.4 + (self.time * 0.65).cos() * 0.055)
            .clamp(-0.20, 0.20);

        let model_matrix = Mat4::from_translation(Vec3::new(local_x, 0.0, 0.0))
            * Mat4::from_rotation_z(pitch)
            * Mat4::from_scale(Vec3::splat(local_scale));

        let forward_dir = Vec3::new(pitch.cos(), pitch.sin(), 0.0).normalize();

        WhalePose {
            time: self.time,
            swim_phase: self.swim_phase,
            fin_phase: self.fin_phase,
            screen_x_norm: self.mode_a_x,
            screen_y_norm: self.mode_a_y,
            tile_size,
            tile_offset: (tile_x, tile_y),
            tile_rect_norm: [tile_x / virt_w, tile_y / virt_h, tile_w / virt_w, tile_h / virt_h],
            model_matrix,
            forward_dir,
            scale: local_scale,
            speed_world: (px_per_sec / tile_h) * 2.0,
        }
    }

    fn update_mode_b(
        &mut self,
        dt: f32,
        speed_factor: f32,
        tile_size: (u32, u32),
        layout: &DisplayLayout,
    ) -> WhalePose {
        let virt_w = layout.bounds.width.max(1) as f32;
        let virt_h = layout.bounds.height.max(1) as f32;
        let tile_w = tile_size.0 as f32;
        let tile_h = tile_size.1 as f32;
        let aspect = layout.bounds.aspect();

        let omega = 0.22 * speed_factor;
        self.mode_b_u = (self.mode_b_u + dt * omega) % TAU;

        let u = self.mode_b_u;
        let eval_path = |theta: f32| -> (Vec3, f32, f32, f32) {
            let x_norm = 0.5 + 0.40 * theta.sin();
            let band = layout.visible_band_at(x_norm);
            let y_bob = (theta * 2.0 + 0.6).sin() * (band.y_half_span * 0.24);
            let y_norm = (band.y_center + y_bob).clamp(0.18, 0.80);

            let z_depth = 1.45 * (theta + 0.9).cos() - 0.35; // [-1.80 .. +1.10]
            let half_h = 2.495_f32;
            let depth_scale = (6.5 - z_depth) / 6.5;
            let x_world = (x_norm * 2.0 - 1.0) * aspect * half_h * depth_scale * 0.88;
            let y_world = (1.0 - y_norm * 2.0) * half_h * depth_scale * 0.86;
            (Vec3::new(x_world, y_world, z_depth), x_norm, y_norm, z_depth)
        };

        let (target_world, x_norm, y_norm, z_depth) = eval_path(u);
        let (next_world, _, _, _) = eval_path(u + 0.04);
        let (prev_world, _, _, _) = eval_path(u - 0.04);

        let tangent = (next_world - prev_world).normalize_or_zero();
        let forward = if tangent.length_squared() > 1e-5 {
            tangent
        } else {
            Vec3::X
        };

        let accel = (next_world - 2.0 * target_world + prev_world) / (0.04 * 0.04);
        let side_ref = forward.cross(Vec3::Y).normalize_or_zero();
        let turn_rate = accel.dot(side_ref);
        let bank_angle = (-turn_rate * 0.055).clamp(-0.42, 0.42);

        let right_raw = forward.cross(Vec3::Y);
        let right = if right_raw.length_squared() > 1e-5 {
            right_raw.normalize()
        } else {
            Vec3::Z
        };
        let up = right.cross(forward).normalize();
        let base_rot = Quat::from_mat3(&glam::Mat3::from_cols(forward, up, right));
        let target_rot = base_rot * Quat::from_rotation_x(bank_angle);

        let target_screen = Vec3::new(x_norm, y_norm, z_depth);
        if !self.initialized_b {
            self.mode_b_screen = target_screen;
            self.mode_b_rot = target_rot;
            self.initialized_b = true;
        } else {
            let pos_blend = 1.0 - (-dt * 5.0).exp();
            let rot_blend = 1.0 - (-dt * 4.0).exp();
            self.mode_b_screen = self.mode_b_screen.lerp(target_screen, pos_blend);
            self.mode_b_rot = self.mode_b_rot.slerp(target_rot, rot_blend);
        }

        let actual_forward = (self.mode_b_rot * Vec3::X).normalize();
        // Bias the whale slightly toward its swimming heading inside the tile so the
        // trailing 3D wake has extra headroom behind it in every direction.
        let lead_x = actual_forward.x * 0.55;
        let tile_x = self.mode_b_screen.x * virt_w - tile_w * (0.50 + actual_forward.x * 0.10);
        let tile_y = self.mode_b_screen.y * virt_h - tile_h * 0.50;

        let local_scale = 1.38_f32;
        let model_matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(local_scale),
            self.mode_b_rot,
            Vec3::new(lead_x, 0.0, self.mode_b_screen.z),
        );

        WhalePose {
            time: self.time,
            swim_phase: self.swim_phase,
            fin_phase: self.fin_phase,
            screen_x_norm: self.mode_b_screen.x,
            screen_y_norm: self.mode_b_screen.y,
            tile_size,
            tile_offset: (tile_x, tile_y),
            tile_rect_norm: [tile_x / virt_w, tile_y / virt_h, tile_w / virt_w, tile_h / virt_h],
            model_matrix,
            forward_dir: actual_forward,
            scale: local_scale,
            speed_world: (next_world - prev_world).length() / 0.08 * omega,
        }
    }
}
