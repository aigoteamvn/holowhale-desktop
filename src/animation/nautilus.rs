//! Nautilus (Titan of the Depths) autonomous desktop AI state machine.
//!
//! Behaviors:
//! 1. **Q — Dredge Line + Mid-Flight W & E Combo**: Throws his giant anchor to
//!    a reachable screen wall edge (`left`, `right`, `top`, or `bottom`), impacts
//!    with sparks, and while reeling on the fly toward the wall activates **W
//!    (Titan's Wrath)** and unleashes **E (Riptide)** concentric geysers that
//!    complete smoothly without cutting off.
//! 2. **Open-Screen Abilities (when NOT near a wall or corner)**:
//!    - **W — Titan's Wrath**: Swirling abyssal holographic energy shield.
//!    - **E — Riptide**: 3 concentric expanding neon water-geyser rings.
//!    - **R — Depth Charge**: Spawns a random minion creep within R range, locks
//!      a target reticle, launches advancing depth-charge geysers, and blasts the
//!      creep sky-high in a knockup explosion.
//! 3. **Starlight Walk Footsteps**: Leaves glowing whale-style starlight ripples
//!    and drifting stardust bursts at every boot step and flight wake.

use std::f32::consts::{PI, TAU};

use glam::Vec2;

use crate::animation::physics::FastRng;
use crate::display::DisplayLayout;
use crate::settings::Settings;

/// Compact tile size with generous margins so Nautilus + W shield + E Riptide
/// rings + Q anchor + wall sparks NEVER clip at any tile edge.
pub const NAUTILUS_TILE_W: u32 = 1408;
pub const NAUTILUS_TILE_H: u32 = 960;

/// Safe max horizontal & vertical hook spans so both ends (Nautilus + E rings
/// and Q Anchor + wall impact sparks) remain strictly inside the tile with padding.
const Q_MAX_DX: f32 = 760.0;
const Q_MAX_DY: f32 = 520.0;

/// Distance from any active screen boundary considered "near a wall or corner".
pub const WALL_PROXIMITY_PX: f32 = 210.0;

/// Fixed-capacity ring buffer size for glowing starlight walk footsteps (zero heap allocs).
pub const MAX_FOOTSTEPS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NautilusAction {
    /// Lumbering deep-sea patrol stride leaving glowing starlight footsteps.
    Walk,
    /// Q — Dredge Line: hook to screen wall edge, then pop W + E on the fly to the wall!
    SkillQ,
    /// W — Titan's Wrath: glowing abyssal water shield around Nautilus.
    SkillW,
    /// E — Riptide: 3 expanding concentric explosive water-geyser rings.
    SkillE,
    /// R — Depth Charge: chase a randomly spawned creep with geysers & knockup.
    SkillR,
}

/// One glowing starlight footstep / wake ripple left behind by Nautilus.
#[derive(Debug, Clone, Copy, Default)]
pub struct FootstepStar {
    pub active: bool,
    pub pos_px: Vec2,
    /// Normalized lifetime `[0.0, 1.0]` (`0.0` = fresh step, `1.0` = faded out).
    pub age: f32,
    /// Deterministic seed for surrounding stardust sparkles.
    pub seed: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct CreepState {
    pub active: bool,
    /// Position in virtual desktop physical pixels.
    pub pos_px: Vec2,
    /// Knockup height in pixels (vertical air launch on R impact).
    pub air_height_px: f32,
    /// Spin angle while knocked up.
    pub spin_rad: f32,
    /// Facing direction (+1 right, -1 left).
    pub facing: f32,
    /// Remaining health fraction `[0.0, 1.0]`.
    pub hp_frac: f32,
    /// Fade-out opacity `[0.0, 1.0]`.
    pub opacity: f32,
}

impl Default for CreepState {
    fn default() -> Self {
        Self {
            active: false,
            pos_px: Vec2::ZERO,
            air_height_px: 0.0,
            spin_rad: 0.0,
            facing: -1.0,
            hp_frac: 1.0,
            opacity: 1.0,
        }
    }
}

/// Complete instantaneous state consumed by the Nautilus digital holographic renderer.
#[derive(Debug, Clone, Copy)]
pub struct NautilusPose {
    pub time: f32,
    pub action: NautilusAction,
    /// Normalized progress `[0.0, 1.0]` within the current action.
    pub action_progress: f32,
    /// Elapsed seconds inside the current action.
    pub action_elapsed: f32,
    /// Nautilus position in virtual desktop physical pixels.
    pub pos_px: Vec2,
    /// Smoothed facing angle in radians (`0` = facing right `+X`, `PI` = facing left `-X`).
    pub facing_yaw: f32,
    /// Smoothed forward lean angle for fluid pose transitions.
    pub smooth_lean: f32,
    /// Smoothed right-arm raise angle for fluid pose transitions.
    pub smooth_arm_raise: f32,
    /// Smoothed held anchor swing angle.
    pub smooth_anchor_swing: f32,
    /// Walking stride phase in radians.
    pub walk_phase: f32,
    /// Anchor tip position in virtual desktop physical pixels (for Q throw/chain).
    pub anchor_world_px: Option<Vec2>,
    /// True when the Q anchor has latched onto the wall edge (triggers spark burst).
    pub q_wall_hit: bool,
    /// Normalized `[0..1]` progress of Q wall impact flash.
    pub q_impact_flash: f32,
    /// True while Nautilus is actively reeling toward the wall along the chain.
    pub q_reeling: bool,
    /// Remaining W shield strength `[0..1]` (smoothly fades in/out; activates mid-Q too!).
    pub w_shield_alpha: f32,
    /// Active E Riptide wave progress (`Some(0..1)` while erupting; completes smoothly even after Q!).
    pub e_wave_progress: Option<f32>,
    /// Active R Depth Charge progress (`Some(0..1)` while travelling/detonating).
    pub r_progress: Option<f32>,
    /// Origin pixel where R Depth Charge was cast.
    pub r_origin_px: Vec2,
    /// Spawned minion creep state for R ultimate.
    pub creep: CreepState,
    /// Glowing starlight footsteps left behind during walking & Q dash.
    pub footsteps: [FootstepStar; MAX_FOOTSTEPS],
    /// Number of currently active footsteps.
    pub footstep_count: usize,
    /// User scale multiplier (`0.3..1.5`).
    pub scale: f32,
    /// DirectComposition tile size `(width, height)`.
    pub tile_size: (u32, u32),
    /// DirectComposition visual offset `(x, y)` in pixels inside overlay HWND.
    pub tile_offset: (f32, f32),
    /// Normalized tile rect `[u0, v0, uw, vh]` for non-adjacent monitor masking.
    pub tile_rect_norm: [f32; 4],
}

pub struct NautilusController {
    rng: FastRng,
    time: f32,
    pos_px: Vec2,
    smooth_focus_px: Vec2,
    target_yaw: f32,
    smooth_yaw: f32,
    smooth_lean: f32,
    smooth_arm_raise: f32,
    smooth_anchor_swing: f32,
    walk_phase: f32,
    last_step_half_cycle: i32,
    q_trail_step_timer: f32,
    action: NautilusAction,
    action_elapsed: f32,
    action_duration: f32,
    walk_target_px: Vec2,
    /// Pending Q wall hook after walking into safe hook range.
    pending_q_after_walk: bool,
    // Q Dredge Line fields
    q_start_px: Vec2,
    q_wall_px: Vec2,
    q_triggered_combo: bool,
    // Persistent W shield & E Riptide timers (so mid-flight W & E NEVER cut off!)
    w_shield_timer: f32,
    w_shield_smooth: f32,
    e_wave_elapsed: f32,
    e_wave_duration: f32,
    e_wave_active: bool,
    // R Depth Charge + Creep fields
    r_origin_px: Vec2,
    creep: CreepState,
    creep_vel_px: Vec2,
    // Starlight walk footsteps ring buffer
    footsteps: [FootstepStar; MAX_FOOTSTEPS],
    footstep_cursor: usize,
    footstep_seq: u32,
    skill_cycle: u32,
    initialized: bool,
}

impl Default for NautilusController {
    fn default() -> Self {
        Self::new()
    }
}

impl NautilusController {
    pub fn new() -> Self {
        Self {
            rng: FastRng::new(0x4E41_5554_494C_5553),
            time: 0.0,
            pos_px: Vec2::new(640.0, 520.0),
            smooth_focus_px: Vec2::new(640.0, 520.0),
            target_yaw: 0.0,
            smooth_yaw: 0.0,
            smooth_lean: 0.10,
            smooth_arm_raise: 0.0,
            smooth_anchor_swing: -0.32,
            walk_phase: 0.0,
            last_step_half_cycle: 0,
            q_trail_step_timer: 0.0,
            action: NautilusAction::Walk,
            action_elapsed: 0.0,
            action_duration: 1.8,
            walk_target_px: Vec2::new(820.0, 520.0),
            pending_q_after_walk: false,
            q_start_px: Vec2::ZERO,
            q_wall_px: Vec2::ZERO,
            q_triggered_combo: false,
            w_shield_timer: 0.0,
            w_shield_smooth: 0.0,
            e_wave_elapsed: 0.0,
            e_wave_duration: 1.45,
            e_wave_active: false,
            r_origin_px: Vec2::ZERO,
            creep: CreepState::default(),
            creep_vel_px: Vec2::ZERO,
            footsteps: [FootstepStar::default(); MAX_FOOTSTEPS],
            footstep_cursor: 0,
            footstep_seq: 1,
            skill_cycle: 0,
            initialized: false,
        }
    }

    /// Force a specific action & progress for deterministic screenshot capture or tests.
    pub fn set_snapshot_action(
        &mut self,
        action: NautilusAction,
        progress: f32,
        layout: &DisplayLayout,
    ) {
        self.ensure_initialized(layout);
        let cx = layout.bounds.width as f32 * 0.5;
        let cy = layout.visible_band_at(0.5).y_center * layout.bounds.height as f32;
        self.pos_px = Vec2::new(cx, cy);
        self.smooth_focus_px = self.pos_px;
        self.target_yaw = 0.0;
        self.smooth_yaw = 0.0;
        self.action = action;
        self.w_shield_timer = 0.0;
        self.w_shield_smooth = 0.0;
        self.e_wave_active = false;
        self.e_wave_elapsed = 0.0;
        self.q_triggered_combo = false;
        self.creep = CreepState::default();
        self.footsteps = [FootstepStar::default(); MAX_FOOTSTEPS];

        match action {
            NautilusAction::Walk => {
                self.walk_target_px = Vec2::new(cx + 360.0, cy);
                self.action_duration = 2.4;
                self.action_elapsed = progress * self.action_duration;
                self.walk_phase = 1.6;
                for i in 0..5 {
                    let frac = (i as f32 + 1.0) / 6.0;
                    self.footsteps[i] = FootstepStar {
                        active: true,
                        pos_px: Vec2::new(
                            cx - 48.0 - i as f32 * 76.0,
                            cy + 88.0 + if i % 2 == 0 { -14.0 } else { 14.0 },
                        ),
                        age: frac * 0.80,
                        seed: 100 + i as u32,
                    };
                }
            }
            NautilusAction::SkillQ => {
                self.q_start_px = Vec2::new(cx - 240.0, cy + 50.0);
                self.q_wall_px = Vec2::new(cx + 360.0, cy - 90.0);
                self.pos_px = self.q_start_px;
                self.smooth_focus_px = self.q_start_px.lerp(self.q_wall_px, 0.5);
                self.action_duration = 2.05;
                self.action_elapsed = progress * self.action_duration;
                if progress >= 0.52 {
                    self.q_triggered_combo = true;
                    self.w_shield_timer = 2.4;
                    self.w_shield_smooth = 0.92;
                    self.e_wave_active = true;
                    self.e_wave_duration = 1.45;
                    self.e_wave_elapsed = ((progress - 0.52) / 0.48).clamp(0.0, 1.0) * 0.95;
                    let dir = (self.q_wall_px - self.q_start_px).normalize_or_zero();
                    let cur = self.q_start_px.lerp(
                        self.q_wall_px - dir * 80.0,
                        ((progress - 0.52) / 0.48).clamp(0.0, 1.0),
                    );
                    for i in 0..4 {
                        self.footsteps[i] = FootstepStar {
                            active: true,
                            pos_px: cur - dir * (55.0 + i as f32 * 52.0),
                            age: (i as f32 + 1.0) * 0.18,
                            seed: 200 + i as u32,
                        };
                    }
                }
            }
            NautilusAction::SkillW => {
                self.action_duration = 2.4;
                self.action_elapsed = progress * self.action_duration;
                self.w_shield_timer = 2.2;
                self.w_shield_smooth = 0.95;
            }
            NautilusAction::SkillE => {
                self.action_duration = 1.9;
                self.action_elapsed = progress * self.action_duration;
                self.e_wave_active = true;
                self.e_wave_duration = 1.45;
                self.e_wave_elapsed = progress * self.e_wave_duration;
            }
            NautilusAction::SkillR => {
                self.r_origin_px = Vec2::new(cx - 220.0, cy + 20.0);
                self.pos_px = self.r_origin_px;
                self.creep = CreepState {
                    active: true,
                    pos_px: Vec2::new(cx + 210.0, cy - 20.0),
                    air_height_px: 0.0,
                    spin_rad: 0.0,
                    facing: -1.0,
                    hp_frac: 1.0,
                    opacity: 1.0,
                };
                self.smooth_focus_px = self.pos_px.lerp(self.creep.pos_px, 0.5);
                self.creep_vel_px = Vec2::new(45.0, -10.0);
                self.action_duration = 2.7;
                self.action_elapsed = progress * self.action_duration;
            }
        }
    }

    /// Check whether `pos` is near any screen wall or corner of the active virtual bounds.
    pub fn is_near_wall_or_corner(pos: Vec2, layout: &DisplayLayout) -> bool {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let x_norm = (pos.x / w.max(1.0)).clamp(0.0, 1.0);
        let band = layout.visible_band_at(x_norm);
        let top = (band.y_center - band.y_half_span) * h;
        let bot = (band.y_center + band.y_half_span) * h;

        pos.x < WALL_PROXIMITY_PX
            || pos.x > (w - WALL_PROXIMITY_PX)
            || pos.y < (top + WALL_PROXIMITY_PX)
            || pos.y > (bot - WALL_PROXIMITY_PX)
    }

    pub fn current_action(&self) -> NautilusAction {
        self.action
    }

    fn spawn_footstep(&mut self, pos_px: Vec2) {
        self.footsteps[self.footstep_cursor] = FootstepStar {
            active: true,
            pos_px,
            age: 0.0,
            seed: self.footstep_seq,
        };
        self.footstep_cursor = (self.footstep_cursor + 1) % MAX_FOOTSTEPS;
        self.footstep_seq = self.footstep_seq.wrapping_add(1);
    }

    fn trigger_e_riptide(&mut self) {
        self.e_wave_active = true;
        self.e_wave_elapsed = 0.0;
        self.e_wave_duration = 1.45;
    }

    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> NautilusPose {
        self.ensure_initialized(layout);

        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.45 + (settings.animation_speed as f32 - 1.0) * 0.14;
        let step_dt = dt * speed_factor;
        let scale = settings.whale_scale as f32 / 100.0;

        self.time += step_dt;
        self.action_elapsed += step_dt;
        if self.w_shield_timer > 0.0 {
            self.w_shield_timer = (self.w_shield_timer - step_dt).max(0.0);
        }
        if self.e_wave_active {
            self.e_wave_elapsed += step_dt;
            if self.e_wave_elapsed >= self.e_wave_duration {
                self.e_wave_active = false;
            }
        }

        // Advance & retire glowing starlight footsteps smoothly over ~1.85s
        for fs in &mut self.footsteps {
            if fs.active {
                fs.age += step_dt / 1.85;
                if fs.age >= 1.0 {
                    fs.active = false;
                }
            }
        }

        if self.action_elapsed >= self.action_duration {
            self.choose_next_action(layout);
        }

        let p = (self.action_elapsed / self.action_duration.max(0.01)).clamp(0.0, 1.0);
        let mut anchor_world_px: Option<Vec2> = None;
        let mut q_wall_hit = false;
        let mut q_impact_flash = 0.0_f32;
        let mut q_reeling = false;
        let mut r_progress: Option<f32> = None;

        match self.action {
            NautilusAction::Walk => {
                let to_target = self.walk_target_px - self.pos_px;
                let dist = to_target.length();
                if dist > 6.0 {
                    let dir = to_target / dist;
                    let step = (165.0 * step_dt).min(dist);
                    self.pos_px += dir * step;
                    self.target_yaw = dir.y.atan2(dir.x);
                    self.walk_phase += step_dt * 4.8;

                    let half_cycle = (self.walk_phase / PI).floor() as i32;
                    if half_cycle != self.last_step_half_cycle {
                        self.last_step_half_cycle = half_cycle;
                        let side_off = if half_cycle % 2 == 0 { -16.0 } else { 16.0 };
                        let foot_px = Vec2::new(
                            self.pos_px.x - dir.x * 16.0,
                            self.pos_px.y + 84.0 * scale + side_off * scale,
                        );
                        self.spawn_footstep(foot_px);
                    }
                } else if self.pending_q_after_walk {
                    // Reached safe wall-hook distance early -> fire Q immediately!
                    self.action_elapsed = self.action_duration;
                }
            }
            NautilusAction::SkillQ => {
                // Q -> W + E Mid-Flight Combo Timeline (2.05s, generous room for smooth flight!):
                // 0.00..0.18: Smooth windup (draw giant anchor back)
                // 0.18..0.44: Fast eased anchor throw to the screen wall edge
                // 0.44..0.52: Wall impact! Sparks & shockwave ring
                // 0.52..1.00: Reel Nautilus smoothly along the chain to the wall,
                //             triggering persistent W (Titan's Wrath) AND E (Riptide)
                //             on the fly (so both finish smoothly even after landing!).
                let dir = (self.q_wall_px - self.q_start_px).normalize_or_zero();
                self.target_yaw = dir.y.atan2(dir.x);

                if p < 0.18 {
                    self.pos_px = self.q_start_px;
                } else if p < 0.44 {
                    let t = (p - 0.18) / 0.26;
                    let ease = 1.0 - (1.0 - t).powi(3);
                    anchor_world_px = Some(self.q_start_px.lerp(self.q_wall_px, ease));
                } else if p < 0.52 {
                    q_wall_hit = true;
                    q_impact_flash = 1.0 - (p - 0.44) / 0.08;
                    anchor_world_px = Some(self.q_wall_px);
                } else {
                    q_wall_hit = true;
                    q_reeling = true;
                    let t = ((p - 0.52) / 0.48).clamp(0.0, 1.0);
                    let ease = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
                    // Stop cleanly with comfortable wall clearance so W & E rings stay visible!
                    let land_px = self.q_wall_px - dir * 92.0;
                    self.pos_px = self.q_start_px.lerp(land_px, ease);
                    anchor_world_px = Some(self.q_wall_px);

                    // Trigger persistent W shield + persistent E Riptide wave ONCE on launch!
                    if !self.q_triggered_combo {
                        self.q_triggered_combo = true;
                        self.w_shield_timer = self.w_shield_timer.max(2.6);
                        self.trigger_e_riptide();
                    }

                    // Shimmering starlight wake bursts along flight path
                    self.q_trail_step_timer += step_dt;
                    if self.q_trail_step_timer >= 0.11 {
                        self.q_trail_step_timer = 0.0;
                        self.spawn_footstep(self.pos_px - dir * 24.0 + Vec2::new(0.0, 48.0 * scale));
                    }
                }
            }
            NautilusAction::SkillW => {
                if p > 0.14 {
                    self.w_shield_timer = self.w_shield_timer.max(2.0);
                }
            }
            NautilusAction::SkillE => {
                if p > 0.18 && !self.e_wave_active && self.action_elapsed < 0.65 {
                    self.trigger_e_riptide();
                }
            }
            NautilusAction::SkillR => {
                let to_creep = self.creep.pos_px - self.pos_px;
                if to_creep.length_squared() > 1.0 {
                    self.target_yaw = to_creep.y.atan2(to_creep.x);
                }
                r_progress = Some(p);

                if p < 0.58 {
                    self.creep.pos_px += self.creep_vel_px * step_dt;
                    self.creep.pos_px = clamp_to_visible(self.creep.pos_px, layout, 90.0);
                    self.creep.facing = if self.creep_vel_px.x >= 0.0 { 1.0 } else { -1.0 };
                    self.creep.air_height_px = 0.0;
                    self.creep.hp_frac = 1.0;
                    self.creep.opacity = 1.0;
                } else {
                    let kt = ((p - 0.58) / 0.36).clamp(0.0, 1.0);
                    let arc = 4.0 * kt * (1.0 - kt);
                    self.creep.air_height_px = arc * 155.0 * scale;
                    self.creep.spin_rad = kt * TAU * 2.2;
                    self.creep.hp_frac = (1.0 - kt * 3.0).max(0.0);
                    self.creep.opacity = if p > 0.88 {
                        ((1.0 - p) / 0.12).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                }
            }
        }

        self.pos_px = clamp_to_visible(self.pos_px, layout, 72.0);

        // --- Smooth Exponential Spring-Damping for Fluid, Graceful Motion ---
        let blend_fast = 1.0 - (-step_dt * 9.5).exp();
        let blend_med = 1.0 - (-step_dt * 6.5).exp();

        let mut dyaw = (self.target_yaw - self.smooth_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.smooth_yaw += dyaw * blend_med;

        let facing_sign = if self.smooth_yaw.cos() >= 0.0 { 1.0_f32 } else { -1.0_f32 };
        let target_lean = match self.action {
            NautilusAction::SkillQ if q_reeling => 0.28 * facing_sign,
            NautilusAction::SkillQ if p < 0.18 => -0.10 * facing_sign,
            NautilusAction::SkillE | NautilusAction::SkillR if p > 0.16 && p < 0.36 => 0.24 * facing_sign,
            _ => 0.10 * facing_sign,
        };
        self.smooth_lean += (target_lean - self.smooth_lean) * blend_fast;

        let target_arm = match self.action {
            NautilusAction::SkillQ => {
                if p < 0.18 { -0.58 } else { 0.58 }
            }
            NautilusAction::SkillW => 0.44,
            NautilusAction::SkillE | NautilusAction::SkillR => {
                if p < 0.18 { 1.25 } else { -0.56 }
            }
            NautilusAction::Walk => self.walk_phase.sin() * 0.22,
        };
        self.smooth_arm_raise += (target_arm - self.smooth_arm_raise) * blend_fast;

        let target_swing = match self.action {
            NautilusAction::Walk => -0.32 + self.walk_phase.sin() * 0.16,
            NautilusAction::SkillQ => -0.32 - (p / 0.18).clamp(0.0, 1.0) * 1.35,
            NautilusAction::SkillE | NautilusAction::SkillR => {
                if p < 0.18 {
                    -0.32 + (p / 0.18) * 2.15
                } else if p < 0.28 {
                    1.83 - ((p - 0.18) / 0.10) * 2.75
                } else {
                    -0.92 + ((p - 0.28) / 0.72) * 0.60
                }
            }
            NautilusAction::SkillW => 0.12 + (self.time * 4.0).sin() * 0.10,
        };
        self.smooth_anchor_swing += (target_swing - self.smooth_anchor_swing) * blend_fast;

        let target_w = (self.w_shield_timer / 1.8).clamp(0.0, 1.0);
        self.w_shield_smooth += (target_w - self.w_shield_smooth) * blend_fast;

        let e_wave_progress = if self.e_wave_active {
            Some((self.e_wave_elapsed / self.e_wave_duration.max(0.01)).clamp(0.0, 1.0))
        } else {
            None
        };

        // --- Smooth Tile Framing (Zero Jumps, Zero Clipping of E/W/Q!) ---
        let virt_w = layout.bounds.width.max(320) as f32;
        let virt_h = layout.bounds.height.max(240) as f32;
        let tile_w = NAUTILUS_TILE_W.min(layout.bounds.width.max(64) as u32);
        let tile_h = NAUTILUS_TILE_H.min(layout.bounds.height.max(64) as u32);

        let target_focus = if let Some(anchor) = anchor_world_px {
            // Exact midpoint of Nautilus and Anchor keeps BOTH Nautilus's E rings and
            // the Anchor's wall sparks centered with maximum padding on every side!
            self.pos_px.lerp(anchor, 0.50)
        } else if self.action == NautilusAction::SkillR && self.creep.active {
            self.pos_px.lerp(self.creep.pos_px, 0.48)
        } else {
            self.pos_px
        };

        // Track tightly during Q/R so the tile NEVER lags behind fast anchor throws,
        // and glide smoothly when transitioning back to Walk so nothing snaps!
        let focus_blend = if anchor_world_px.is_some() || self.action == NautilusAction::SkillR {
            1.0 - (-step_dt * 18.0).exp()
        } else {
            1.0 - (-step_dt * 7.5).exp()
        };
        self.smooth_focus_px = self.smooth_focus_px.lerp(target_focus, focus_blend);

        // Hard safety invariant: guarantee `self.pos_px` (plus E Riptide margin) and
        // `anchor_world_px` are ALWAYS inside the tile rect even during fast damping!
        let half_tw = tile_w as f32 * 0.5;
        let half_th = tile_h as f32 * 0.5;
        if let Some(anchor) = anchor_world_px {
            let min_x = self.pos_px.x.min(anchor.x);
            let max_x = self.pos_px.x.max(anchor.x);
            let min_y = self.pos_px.y.min(anchor.y);
            let max_y = self.pos_px.y.max(anchor.y);
            let mid = Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
            if (self.smooth_focus_px.x - min_x) > (half_tw - 220.0)
                || (max_x - self.smooth_focus_px.x) > (half_tw - 220.0)
            {
                self.smooth_focus_px.x = mid.x;
            }
            if (self.smooth_focus_px.y - min_y) > (half_th - 180.0)
                || (max_y - self.smooth_focus_px.y) > (half_th - 180.0)
            {
                self.smooth_focus_px.y = mid.y;
            }
        }

        let tile_x = self.smooth_focus_px.x - half_tw;
        let tile_y = self.smooth_focus_px.y - half_th;
        let footstep_count = self.footsteps.iter().filter(|f| f.active).count();

        NautilusPose {
            time: self.time,
            action: self.action,
            action_progress: p,
            action_elapsed: self.action_elapsed,
            pos_px: self.pos_px,
            facing_yaw: self.smooth_yaw,
            smooth_lean: self.smooth_lean,
            smooth_arm_raise: self.smooth_arm_raise,
            smooth_anchor_swing: self.smooth_anchor_swing,
            walk_phase: self.walk_phase,
            anchor_world_px,
            q_wall_hit,
            q_impact_flash,
            q_reeling,
            w_shield_alpha: self.w_shield_smooth,
            e_wave_progress,
            r_progress,
            r_origin_px: self.r_origin_px,
            creep: self.creep,
            footsteps: self.footsteps,
            footstep_count,
            scale,
            tile_size: (tile_w, tile_h),
            tile_offset: (tile_x, tile_y),
            tile_rect_norm: [
                tile_x / virt_w,
                tile_y / virt_h,
                tile_w as f32 / virt_w,
                tile_h as f32 / virt_h,
            ],
        }
    }

    fn ensure_initialized(&mut self, layout: &DisplayLayout) {
        if self.initialized {
            return;
        }
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let start_x = w * 0.28;
        let band = layout.visible_band_at(0.28);
        // Start slightly above vertical center so the top screen wall is immediately in safe Q range!
        let vis_top = (band.y_center - band.y_half_span) * h;
        let start_y = (vis_top + 420.0).min(band.y_center * h);
        self.pos_px = Vec2::new(start_x, start_y);
        self.smooth_focus_px = self.pos_px;
        self.start_skill_q_or_approach(layout);
        self.initialized = true;
    }

    fn choose_next_action(&mut self, layout: &DisplayLayout) {
        self.creep.active = false;
        self.action_elapsed = 0.0;

        if self.pending_q_after_walk {
            self.pending_q_after_walk = false;
            self.start_skill_q_or_approach(layout);
            return;
        }

        let near_wall = Self::is_near_wall_or_corner(self.pos_px, layout);

        if near_wall {
            if self.action == NautilusAction::SkillQ {
                self.start_walk_to_open_space(layout);
            } else if self.rng.next_f32() < 0.65 {
                self.start_skill_q_or_approach(layout);
            } else {
                self.start_walk_to_open_space(layout);
            }
            return;
        }

        if self.action != NautilusAction::Walk && self.rng.next_f32() < 0.38 {
            self.start_walk_to_open_space(layout);
            return;
        }

        let pick = self.skill_cycle % 4;
        self.skill_cycle = self.skill_cycle.wrapping_add(1);
        match pick {
            0 => self.start_skill_r(layout),
            1 => self.start_skill_e(),
            2 => self.start_skill_w(),
            _ => self.start_skill_q_or_approach(layout),
        }
    }

    fn start_walk_to_open_space(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let margin_x = (WALL_PROXIMITY_PX + 80.0).min(w * 0.32);
        let dir_x = if self.pos_px.x < w * 0.35 {
            1.0
        } else if self.pos_px.x > w * 0.65 {
            -1.0
        } else if self.rng.next_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };
        let tx = (self.pos_px.x + dir_x * self.rng.range(260.0, 440.0)).clamp(margin_x, w - margin_x);
        let band = layout.visible_band_at((tx / w.max(1.0)).clamp(0.0, 1.0));
        let top = (band.y_center - band.y_half_span) * h + WALL_PROXIMITY_PX.min(band.y_half_span * h * 0.45);
        let bot = (band.y_center + band.y_half_span) * h - WALL_PROXIMITY_PX.min(band.y_half_span * h * 0.45);
        let ty = self.rng.range(top.min(bot), top.max(bot));

        self.walk_target_px = Vec2::new(tx, ty);
        self.pending_q_after_walk = false;
        self.action = NautilusAction::Walk;
        self.action_duration = self.rng.range(2.0, 3.0);
    }

    /// Pick a screen wall edge strictly inside safe tile bounds (`|dx| <= Q_MAX_DX`,
    /// `|dy| <= Q_MAX_DY`) so neither Nautilus's E/W rings nor the Q wall impact EVER
    /// clip the tile. If all 4 walls are temporarily farther away (e.g. dead center
    /// of a tall 1440p monitor), smoothly stride toward the nearest wall edge first
    /// leaving starlight footsteps, then fire Q as soon as it enters range!
    fn start_skill_q_or_approach(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let x_norm = (self.pos_px.x / w.max(1.0)).clamp(0.0, 1.0);
        let band = layout.visible_band_at(x_norm);
        let vis_top = (band.y_center - band.y_half_span) * h + 22.0;
        let vis_bot = (band.y_center + band.y_half_span) * h - 22.0;

        let fits_tile = |target: Vec2| -> bool {
            let d = target - self.pos_px;
            d.length() >= 250.0 && d.x.abs() <= Q_MAX_DX && d.y.abs() <= Q_MAX_DY
        };

        let mut candidates: Vec<Vec2> = Vec::with_capacity(4);

        // 1. Left wall edge
        let left_y = self
            .rng
            .range((self.pos_px.y - 260.0).max(vis_top + 60.0), (self.pos_px.y + 260.0).min((vis_bot - 60.0).max(vis_top + 70.0)));
        let left_t = Vec2::new(22.0, left_y);
        if fits_tile(left_t) {
            candidates.push(left_t);
        }

        // 2. Right wall edge
        let right_y = self
            .rng
            .range((self.pos_px.y - 260.0).max(vis_top + 60.0), (self.pos_px.y + 260.0).min((vis_bot - 60.0).max(vis_top + 70.0)));
        let right_t = Vec2::new(w - 22.0, right_y);
        if fits_tile(right_t) {
            candidates.push(right_t);
        }

        // 3. Top wall edge (diagonal sweep across Monitor 1 <-> Monitor 2!)
        let horiz_bias = if self.pos_px.x < w * 0.5 {
            self.rng.range(240.0, 560.0)
        } else {
            self.rng.range(-560.0, -240.0)
        };
        let top_x = (self.pos_px.x + horiz_bias).clamp(80.0, w - 80.0);
        let top_band = layout.visible_band_at((top_x / w.max(1.0)).clamp(0.0, 1.0));
        let top_y = (top_band.y_center - top_band.y_half_span) * h + 22.0;
        let top_t = Vec2::new(top_x, top_y);
        if fits_tile(top_t) {
            candidates.push(top_t);
        }

        // 4. Bottom wall edge (diagonal sweep across monitors!)
        let bot_x = (self.pos_px.x + horiz_bias).clamp(80.0, w - 80.0);
        let bot_band = layout.visible_band_at((bot_x / w.max(1.0)).clamp(0.0, 1.0));
        let bot_y = (bot_band.y_center + bot_band.y_half_span) * h - 22.0;
        let bot_t = Vec2::new(bot_x, bot_y);
        if fits_tile(bot_t) {
            candidates.push(bot_t);
        }

        if let Some(&chosen) = (!candidates.is_empty()).then(|| {
            let idx = (self.rng.next_u64() as usize) % candidates.len();
            &candidates[idx]
        }) {
            self.q_start_px = self.pos_px;
            self.q_wall_px = chosen;
            self.q_triggered_combo = false;
            self.q_trail_step_timer = 0.0;
            self.pending_q_after_walk = false;
            self.action = NautilusAction::SkillQ;
            self.action_duration = 2.05;
        } else {
            // Walk smoothly into safe Q range of the nearer top/bottom wall first!
            let aim_top = (self.pos_px.y - vis_top) <= (vis_bot - self.pos_px.y);
            let target_y = if aim_top {
                vis_top + 420.0
            } else {
                vis_bot - 420.0
            };
            let target_x = (self.pos_px.x + horiz_bias * 0.35).clamp(160.0, w - 160.0);
            self.walk_target_px = Vec2::new(target_x, target_y.clamp(vis_top + 120.0, vis_bot - 120.0));
            self.pending_q_after_walk = true;
            self.action = NautilusAction::Walk;
            self.action_duration = 1.8;
        }
    }

    fn start_skill_w(&mut self) {
        self.action = NautilusAction::SkillW;
        self.action_duration = 2.4;
    }

    fn start_skill_e(&mut self) {
        self.action = NautilusAction::SkillE;
        self.action_duration = 1.9;
    }

    fn start_skill_r(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let mut dir_x = if self.pos_px.x < w * 0.35 {
            self.rng.range(0.65, 1.0)
        } else if self.pos_px.x > w * 0.65 {
            self.rng.range(-1.0, -0.65)
        } else if self.rng.next_f32() < 0.5 {
            self.rng.range(0.65, 1.0)
        } else {
            self.rng.range(-1.0, -0.65)
        };
        let dir_y = self.rng.range(-0.35, 0.35);
        let dir = Vec2::new(dir_x, dir_y).normalize_or_zero();
        dir_x = dir.x;

        let dist = self.rng.range(310.0, 490.0);
        let raw_creep = self.pos_px + dir * dist;
        let creep_pos = clamp_to_visible(raw_creep, layout, 100.0);

        self.r_origin_px = self.pos_px;
        self.creep = CreepState {
            active: true,
            pos_px: creep_pos,
            air_height_px: 0.0,
            spin_rad: 0.0,
            facing: if dir_x >= 0.0 { 1.0 } else { -1.0 },
            hp_frac: 1.0,
            opacity: 1.0,
        };
        self.creep_vel_px = Vec2::new(dir_x * 65.0, dir.y * 25.0);
        self.action = NautilusAction::SkillR;
        self.action_duration = 2.7;
    }
}

fn clamp_to_visible(p: Vec2, layout: &DisplayLayout, pad: f32) -> Vec2 {
    let w = layout.bounds.width.max(1) as f32;
    let h = layout.bounds.height.max(1) as f32;
    let x = p.x.clamp(pad, (w - pad).max(pad));
    let band = layout.visible_band_at((x / w).clamp(0.0, 1.0));
    let y_min = ((band.y_center - band.y_half_span) * h + pad).min(h - pad);
    let y_max = ((band.y_center + band.y_half_span) * h - pad).max(y_min);
    Vec2::new(x, p.y.clamp(y_min, y_max))
}
