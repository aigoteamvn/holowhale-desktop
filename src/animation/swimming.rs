//! Swimming trajectory and organic body-motion controller for Mode A (2D side-view)
//! and Mode B (3D holographic swimming with smooth orientation transitions).

use std::f32::consts::TAU;

use glam::{Mat4, Quat, Vec3};

use crate::display::DisplayLayout;
use crate::settings::{AnimationMode, Settings};

/// Snapshot of the whale's instantaneous world transform and organic motion phases.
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
    /// World-space model matrix for Mode B (3D) or Mode A (2D-in-3D ortho).
    pub model_matrix: Mat4,
    /// World-space forward unit vector (used for trail advection).
    pub forward_dir: Vec3,
    /// Uniform scale factor applied to the whale.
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
    /// Smoothed 3D position for Mode B.
    mode_b_pos: Vec3,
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
            mode_b_pos: Vec3::ZERO,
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
                // Position gracefully crossing the center/boundary across monitors.
                self.mode_a_x = 0.50;
                self.mode_a_y = layout.visible_band_at(0.50).y_center;
            }
            AnimationMode::ModeB => {
                // Heroic 3/4 view gliding across center-right turning gracefully toward the viewer.
                self.mode_b_u = 0.28;
                self.initialized_b = false;
            }
        }
    }

    /// Advance animation by `dt` seconds and return the updated `WhalePose`.
    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> WhalePose {
        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.35 + (settings.animation_speed as f32 - 1.0) * 0.16; // ~0.35..1.79
        let scale_pct = settings.whale_scale as f32 / 100.0;

        self.time += dt * speed_factor;
        self.swim_phase = (self.swim_phase + dt * speed_factor * 3.1) % TAU;
        self.fin_phase = (self.fin_phase + dt * speed_factor * 1.9) % TAU;

        match settings.animation_mode {
            AnimationMode::ModeA => self.update_mode_a(dt, speed_factor, scale_pct, layout),
            AnimationMode::ModeB => self.update_mode_b(dt, speed_factor, scale_pct, layout),
        }
    }

    fn update_mode_a(
        &mut self,
        dt: f32,
        speed_factor: f32,
        scale_pct: f32,
        layout: &DisplayLayout,
    ) -> WhalePose {
        let aspect = layout.bounds.aspect();
        let ref_h = layout.reference_height_px();
        let virt_h = layout.bounds.height.max(1) as f32;

        // World ortho height is [-1.0, +1.0] (total height 2.0), width is [-aspect, +aspect].
        // Whale local length is 2.0 (x in [-1, 1]).
        // Scale whale relative to reference monitor height so it looks crisp on both monitors.
        let whale_half_len_world = 0.52 * (ref_h / virt_h) * scale_pct;
        let margin_norm = (whale_half_len_world * 1.55) / (2.0 * aspect).max(1.0);

        // Swim speed in pixels/sec normalized to total virtual width so apparent speed stays
        // consistent regardless of single vs dual monitor count.
        let px_per_sec = 175.0 * speed_factor;
        let dx_norm = (px_per_sec * dt) / (layout.bounds.width.max(1) as f32);

        self.mode_a_x += dx_norm;
        if self.mode_a_x > 1.0 + margin_norm {
            self.mode_a_x = -margin_norm;
        }

        let band = layout.visible_band_at(self.mode_a_x);
        let gentle_bob = (self.time * 0.65).sin() * (band.y_half_span * 0.24);
        let target_y = (band.y_center + gentle_bob).clamp(0.16, 0.84);
        // Smooth vertical glide when transitioning between monitors of different heights.
        let lerp_alpha = 1.0 - (-dt * 3.2).exp();
        self.mode_a_y += (target_y - self.mode_a_y) * lerp_alpha;

        // Convert normalized screen coords -> ortho world coords (x in [-aspect, aspect], y in [-1, 1]).
        let world_x = (self.mode_a_x * 2.0 - 1.0) * aspect;
        let world_y = 1.0 - self.mode_a_y * 2.0;

        // Slight organic pitch matching vertical glide velocity.
        let pitch = ((self.mode_a_y - target_y) * 2.4 + (self.time * 0.65).cos() * 0.055)
            .clamp(-0.22, 0.22);

        let model_matrix = Mat4::from_translation(Vec3::new(world_x, world_y, 0.0))
            * Mat4::from_rotation_z(pitch)
            * Mat4::from_scale(Vec3::splat(whale_half_len_world));

        let forward_dir = Vec3::new(pitch.cos(), pitch.sin(), 0.0).normalize();

        WhalePose {
            time: self.time,
            swim_phase: self.swim_phase,
            fin_phase: self.fin_phase,
            screen_x_norm: self.mode_a_x,
            screen_y_norm: self.mode_a_y,
            model_matrix,
            forward_dir,
            scale: whale_half_len_world,
            speed_world: (px_per_sec / virt_h) * 2.0,
        }
    }

    fn update_mode_b(
        &mut self,
        dt: f32,
        speed_factor: f32,
        scale_pct: f32,
        layout: &DisplayLayout,
    ) -> WhalePose {
        let aspect = layout.bounds.aspect();
        let ref_h = layout.reference_height_px();
        let virt_h = layout.bounds.height.max(1) as f32;

        // Parametric 3D sweeping Lissajous / ocean-current path across both monitors,
        // periodically curving toward the viewer (+Z) and gliding away (-Z).
        let omega = 0.22 * speed_factor;
        self.mode_b_u = (self.mode_b_u + dt * omega) % TAU;

        let u = self.mode_b_u;
        let eval_path = |theta: f32| -> (Vec3, f32, f32) {
            // Sweeps smoothly across the full multi-monitor horizontal span.
            let x_norm = 0.5 + 0.40 * theta.sin();
            let band = layout.visible_band_at(x_norm);
            let y_bob = (theta * 2.0 + 0.6).sin() * (band.y_half_span * 0.26);
            let y_norm = (band.y_center + y_bob).clamp(0.18, 0.80);

            // Perspective camera sits at z = +6.5 looking at z = 0 with fov_y = 42 deg.
            // At z = 0, visible half-height = 6.5 * tan(21 deg) ≈ 2.495.
            let half_h_at_zero = 2.495_f32;
            let z_depth = 1.65 * (theta * 1.0 + 0.9).cos() - 0.35; // [-2.0 .. +1.3]
            let depth_scale = (6.5 - z_depth) / 6.5;
            let x_world = (x_norm * 2.0 - 1.0) * aspect * half_h_at_zero * depth_scale * 0.88;
            let y_world = (1.0 - y_norm * 2.0) * half_h_at_zero * depth_scale * 0.86;
            (Vec3::new(x_world, y_world, z_depth), x_norm, y_norm)
        };

        let (target_pos, x_norm, y_norm) = eval_path(u);
        let (next_pos, _, _) = eval_path(u + 0.04);
        let (prev_pos, _, _) = eval_path(u - 0.04);

        let tangent = (next_pos - prev_pos).normalize_or_zero();
        let forward = if tangent.length_squared() > 1e-5 {
            tangent
        } else {
            Vec3::X
        };

        // Compute natural banking (roll) proportional to horizontal turning curvature.
        let accel = (next_pos - 2.0 * target_pos + prev_pos) / (0.04 * 0.04);
        let side_ref = forward.cross(Vec3::Y).normalize_or_zero();
        let turn_rate = accel.dot(side_ref);
        let bank_angle = (-turn_rate * 0.055).clamp(-0.42, 0.42);

        // Build orthonormal basis where local +X = forward, +Y = dorsal up, +Z = right side.
        let right_raw = forward.cross(Vec3::Y);
        let right = if right_raw.length_squared() > 1e-5 {
            right_raw.normalize()
        } else {
            Vec3::Z
        };
        let up = right.cross(forward).normalize();
        let base_rot = Quat::from_mat3(&glam::Mat3::from_cols(forward, up, right));
        let target_rot = base_rot * Quat::from_rotation_x(bank_angle);

        if !self.initialized_b {
            self.mode_b_pos = target_pos;
            self.mode_b_rot = target_rot;
            self.initialized_b = true;
        } else {
            let pos_blend = 1.0 - (-dt * 5.0).exp();
            let rot_blend = 1.0 - (-dt * 4.0).exp();
            self.mode_b_pos = self.mode_b_pos.lerp(target_pos, pos_blend);
            self.mode_b_rot = self.mode_b_rot.slerp(target_rot, rot_blend);
        }

        let scale = 1.48 * (ref_h / virt_h) * scale_pct;
        let model_matrix = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            self.mode_b_rot,
            self.mode_b_pos,
        );

        let actual_forward = (self.mode_b_rot * Vec3::X).normalize();

        WhalePose {
            time: self.time,
            swim_phase: self.swim_phase,
            fin_phase: self.fin_phase,
            screen_x_norm: x_norm,
            screen_y_norm: y_norm,
            model_matrix,
            forward_dir: actual_forward,
            scale,
            speed_world: (next_pos - prev_pos).length() / 0.08 * omega,
        }
    }
}
