//! Amumu (The Sad Mummy) autonomous desktop AI state machine.
//!
//! Authentic League of Legends abilities + cute desktop behaviors:
//! - **Passive — Cursed Touch**: Basic attacks and R mark hit creeps with Curse
//!   for 3.0s (visible arcane curse rune + bonus true-damage sparkle on magic hits).
//! - **Q — Bandage Toss (2 Charges)**: Throws a sticky neon bandage ribbon to a
//!   creep, stunning it for 1.0s and pulling Amumu swiftly to it. Stores up to 2 charges.
//! - **W — Despair (Toggle)**: Continuous glowing cyan pool of crying tears around
//!   Amumu's feet that damages nearby creeps every tick and refreshes Curse.
//! - **E — Tantrum**: Adorable angry stomp/spin unleashing a radial emerald-cyan
//!   shockwave ring + anger sparks around Amumu.
//! - **R — Curse of the Sad Mummy**: Massive glowing Egyptian-rune bandage web
//!   entangling all nearby creeps, applying Curse, and stunning them for 1.5s.
//! - **All-In Lockdown Combo**:
//!   `W (toggle on) -> Q1 -> Auto-Attack -> E -> R -> Auto-Attack -> Q2`
//!   chaining crowd control across 2–3 spawned holographic creeps!
//! - **Cute Idle Behaviors**: Sitting sad with chin in hand crying glowing tears
//!   & floating Egyptian runes (`SitSad`), bouncy waddle walk across monitors
//!   leaving starlight + teardrop footsteps (`Walk`), excited little hop when new
//!   creeps appear (`ExcitedHop`), and sulking when the fight ends (`Sulk`).

use std::f32::consts::{PI, TAU};

use glam::Vec2;

use crate::animation::nautilus::FootstepStar;
use crate::animation::physics::FastRng;
use crate::display::DisplayLayout;
use crate::settings::Settings;

/// Compact DirectComposition tile size matching Nautilus (ample room for Amumu,
/// 2–3 creeps, Q bandage stretch, W tear pool, E wave, and full R mandala with zero clipping).
pub const AMUMU_TILE_W: u32 = 1408;
pub const AMUMU_TILE_H: u32 = 960;

/// Maximum simultaneous holographic minion creeps in Amumu's combo arena.
pub const MAX_AMUMU_CREEPS: usize = 3;

/// Fixed-capacity ring buffer for glowing starlight + teardrop walk footsteps.
pub const MAX_AMUMU_FOOTSTEPS: usize = 16;

/// Maximum safe span between Amumu and any creep/Q target so the entire arena
/// stays strictly inside the `1408x960` tile with generous visual margins.
const ARENA_MAX_DX: f32 = 460.0;
const ARENA_MAX_DY: f32 = 220.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmumuAction {
    /// Splash-art idle pose: sitting down sad, chin in hand, crying glowing cyan
    /// tears while floating Egyptian runes & stardust drift around him.
    SitSad,
    /// Cute bouncy mummy waddle across monitors leaving starlight & teardrop steps.
    Walk,
    /// Cute excited double-hop when a group of new "friends" (creeps) spawns!
    ExcitedHop,
    /// Toggle W (Despair) on — continuous glowing tear pool around Amumu.
    ComboToggleW,
    /// Q1 — Bandage Toss (Charge 1/2): toss bandage, stun creep 1.0s, pull to target.
    ComboQ1,
    /// Auto-Attack 1: cute mummy headbutt/slap applying Passive: Cursed Touch (3s).
    ComboAuto1,
    /// E — Tantrum: angry adorable radial emerald-cyan burst around Amumu.
    ComboE,
    /// R — Curse of the Sad Mummy: huge Egyptian-rune bandage web stunning all nearby creeps (1.5s).
    ComboR,
    /// Auto-Attack 2: follow-up slap on cursed & stunned creeps.
    ComboAuto2,
    /// Q2 — Bandage Toss (Charge 2/2): chain second bandage charge to fleeing creep!
    ComboQ2,
    /// Brief sad sulk after creeps vanish ("Aww, they left again...").
    Sulk,
}

/// One holographic minion creep inside Amumu's combo arena.
#[derive(Debug, Clone, Copy)]
pub struct AmumuCreep {
    pub active: bool,
    /// Position in virtual desktop physical pixels.
    pub pos_px: Vec2,
    /// Facing direction (+1 right, -1 left).
    pub facing: f32,
    /// Remaining health fraction `[0.0, 1.0]`.
    pub hp_frac: f32,
    /// Fade opacity `[0.0, 1.0]`.
    pub opacity: f32,
    /// Remaining **Passive — Cursed Touch** duration in seconds (`>0` shows glowing Curse rune).
    pub curse_timer: f32,
    /// Remaining **Stun** duration in seconds (`>0` shows orbiting yellow stun stars).
    pub stun_timer: f32,
    /// Remaining **R / Q Bandage Entangle** visual timer (`>0` shows glowing bandage wraps).
    pub entangled_timer: f32,
    /// Brief hit flash `[0.0, 1.0]` on damage (including Passive true-damage sparkle).
    pub hit_flash: f32,
    /// Cute hop/flinch height in pixels when hit.
    pub flinch_px: f32,
}

impl Default for AmumuCreep {
    fn default() -> Self {
        Self {
            active: false,
            pos_px: Vec2::ZERO,
            facing: -1.0,
            hp_frac: 1.0,
            opacity: 1.0,
            curse_timer: 0.0,
            stun_timer: 0.0,
            entangled_timer: 0.0,
            hit_flash: 0.0,
            flinch_px: 0.0,
        }
    }
}

/// Complete instantaneous state consumed by the digital holographic Amumu renderer.
#[derive(Debug, Clone, Copy)]
pub struct AmumuPose {
    pub time: f32,
    pub action: AmumuAction,
    /// Normalized progress `[0.0, 1.0]` within the current action.
    pub action_progress: f32,
    /// Amumu center position in virtual desktop physical pixels.
    pub pos_px: Vec2,
    /// Smoothed facing angle (`0` = right, `PI` = left).
    pub facing_yaw: f32,
    /// Smoothed hop/bounce height in body units.
    pub hop_offset: f32,
    /// Smoothed sit blend `[0.0 = standing, 1.0 = sitting sad chin-in-hand]`.
    pub sit_blend: f32,
    /// Smoothed anger flare `[0.0 = sad, 1.0 = E Tantrum angry brows/eyes]`.
    pub anger_blend: f32,
    /// Smoothed headbutt/slap lunge `[0.0, 1.0]` for basic attacks.
    pub attack_lunge: f32,
    /// Walking stride phase in radians.
    pub walk_phase: f32,
    /// Remaining stored Q Bandage Toss charges (`0..=2`).
    pub q_charges: u8,
    /// Active Q Bandage tip in virtual desktop physical pixels (`Some` during Q1/Q2).
    pub q_bandage_tip_px: Option<Vec2>,
    /// True once Q bandage has latched onto the target creep (stun + pull phase).
    pub q_latched: bool,
    /// True while Amumu is zipping along the bandage toward the target.
    pub q_pulling: bool,
    /// Smoothed **W — Despair** tear pool intensity `[0.0, 1.0]`.
    pub w_despair_alpha: f32,
    /// Active **E — Tantrum** radial wave progress (`Some(0..1)`).
    pub e_tantrum_progress: Option<f32>,
    /// Active **R — Curse of the Sad Mummy** ground mandala progress (`Some(0..1)`).
    pub r_curse_progress: Option<f32>,
    /// Center pixel where R was cast.
    pub r_origin_px: Vec2,
    /// Up to 3 spawned holographic creeps.
    pub creeps: [AmumuCreep; MAX_AMUMU_CREEPS],
    /// Starlight + teardrop footsteps left behind during walk & Q zip.
    pub footsteps: [FootstepStar; MAX_AMUMU_FOOTSTEPS],
    pub footstep_count: usize,
    /// User scale multiplier (`0.3..1.5`).
    pub scale: f32,
    /// DirectComposition tile size `(width, height)`.
    pub tile_size: (u32, u32),
    /// DirectComposition visual offset `(x, y)` inside overlay HWND.
    pub tile_offset: (f32, f32),
    /// Normalized tile rect `[u0, v0, uw, vh]` for non-adjacent monitor masking.
    pub tile_rect_norm: [f32; 4],
}

pub struct AmumuController {
    rng: FastRng,
    time: f32,
    pos_px: Vec2,
    smooth_focus_px: Vec2,
    target_yaw: f32,
    smooth_yaw: f32,
    smooth_sit: f32,
    smooth_anger: f32,
    smooth_lunge: f32,
    walk_phase: f32,
    last_step_half_cycle: i32,
    trail_step_timer: f32,
    action: AmumuAction,
    action_elapsed: f32,
    action_duration: f32,
    walk_target_px: Vec2,
    // Q Bandage Toss state (2 charges)
    q_charges: u8,
    q_start_px: Vec2,
    q_target_idx: usize,
    q_latched_triggered: bool,
    // W Despair toggle & periodic tick
    w_active: bool,
    w_smooth: f32,
    w_tick_accum: f32,
    // E Tantrum persistent wave
    e_active: bool,
    e_elapsed: f32,
    e_duration: f32,
    e_hit_applied: bool,
    // R Curse of the Sad Mummy persistent wave
    r_active: bool,
    r_elapsed: f32,
    r_duration: f32,
    r_origin_px: Vec2,
    r_hit_applied: bool,
    // Basic attack trigger guard
    auto_hit_applied: bool,
    // Creeps & footsteps
    creeps: [AmumuCreep; MAX_AMUMU_CREEPS],
    creep_vels: [Vec2; MAX_AMUMU_CREEPS],
    footsteps: [FootstepStar; MAX_AMUMU_FOOTSTEPS],
    footstep_cursor: usize,
    footstep_seq: u32,
    cycle_counter: u32,
    initialized: bool,
}

impl Default for AmumuController {
    fn default() -> Self {
        Self::new()
    }
}

impl AmumuController {
    pub fn new() -> Self {
        Self {
            rng: FastRng::new(0x414D_554D_555F_5341),
            time: 0.0,
            pos_px: Vec2::new(720.0, 520.0),
            smooth_focus_px: Vec2::new(720.0, 520.0),
            target_yaw: 0.0,
            smooth_yaw: 0.0,
            smooth_sit: 0.0,
            smooth_anger: 0.0,
            smooth_lunge: 0.0,
            walk_phase: 0.0,
            last_step_half_cycle: 0,
            trail_step_timer: 0.0,
            action: AmumuAction::SitSad,
            action_elapsed: 0.0,
            action_duration: 2.2,
            walk_target_px: Vec2::new(960.0, 520.0),
            q_charges: 2,
            q_start_px: Vec2::ZERO,
            q_target_idx: 0,
            q_latched_triggered: false,
            w_active: false,
            w_smooth: 0.0,
            w_tick_accum: 0.0,
            e_active: false,
            e_elapsed: 0.0,
            e_duration: 0.95,
            e_hit_applied: false,
            r_active: false,
            r_elapsed: 0.0,
            r_duration: 1.85,
            r_origin_px: Vec2::ZERO,
            r_hit_applied: false,
            auto_hit_applied: false,
            creeps: [AmumuCreep::default(); MAX_AMUMU_CREEPS],
            creep_vels: [Vec2::ZERO; MAX_AMUMU_CREEPS],
            footsteps: [FootstepStar::default(); MAX_AMUMU_FOOTSTEPS],
            footstep_cursor: 0,
            footstep_seq: 1,
            cycle_counter: 0,
            initialized: false,
        }
    }

    /// Force a deterministic showcase action for screenshots and unit verification.
    pub fn set_snapshot_action(
        &mut self,
        action: AmumuAction,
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
        self.w_active = false;
        self.w_smooth = 0.0;
        self.e_active = false;
        self.e_elapsed = 0.0;
        self.r_active = false;
        self.r_elapsed = 0.0;
        self.q_charges = 2;
        self.q_latched_triggered = false;
        self.creeps = [AmumuCreep::default(); MAX_AMUMU_CREEPS];
        self.footsteps = [FootstepStar::default(); MAX_AMUMU_FOOTSTEPS];
        self.smooth_sit = 0.0;
        self.smooth_anger = 0.0;
        self.smooth_lunge = 0.0;

        match action {
            AmumuAction::SitSad => {
                self.action_duration = 2.6;
                self.action_elapsed = progress * self.action_duration;
                self.smooth_sit = 1.0;
            }
            AmumuAction::Walk => {
                self.walk_target_px = Vec2::new(cx + 320.0, cy);
                self.action_duration = 2.4;
                self.action_elapsed = progress * self.action_duration;
                self.walk_phase = 1.4;
                for i in 0..5 {
                    self.footsteps[i] = FootstepStar {
                        active: true,
                        pos_px: Vec2::new(
                            cx - 56.0 - i as f32 * 66.0,
                            cy + 78.0 + if i % 2 == 0 { -12.0 } else { 12.0 },
                        ),
                        age: (i as f32 + 1.0) * 0.14,
                        seed: 300 + i as u32,
                    };
                }
            }
            AmumuAction::ComboQ1 => {
                self.q_start_px = Vec2::new(cx - 210.0, cy + 25.0);
                self.pos_px = self.q_start_px;
                self.q_target_idx = 0;
                self.q_charges = 1;
                self.w_active = true;
                self.w_smooth = 0.92;
                self.creeps[0] = AmumuCreep {
                    active: true,
                    pos_px: Vec2::new(cx + 210.0, cy - 25.0),
                    facing: -1.0,
                    hp_frac: 0.78,
                    opacity: 1.0,
                    curse_timer: 2.5,
                    stun_timer: 0.9,
                    entangled_timer: 0.9,
                    hit_flash: 0.6,
                    flinch_px: 14.0,
                };
                self.creeps[1] = AmumuCreep {
                    active: true,
                    pos_px: Vec2::new(cx + 310.0, cy + 75.0),
                    facing: -1.0,
                    hp_frac: 1.0,
                    opacity: 1.0,
                    ..Default::default()
                };
                self.smooth_focus_px = self.pos_px.lerp(self.creeps[0].pos_px, 0.5);
                self.action_duration = 1.25;
                self.action_elapsed = progress * self.action_duration;
                self.q_latched_triggered = progress >= 0.44;
            }
            AmumuAction::ComboE => {
                self.w_active = true;
                self.w_smooth = 0.95;
                self.e_active = true;
                self.e_hit_applied = true;
                self.e_duration = 0.95;
                self.e_elapsed = progress * self.e_duration;
                self.smooth_anger = 0.95;
                self.q_charges = 1;
                for (idx, off) in [
                    Vec2::new(155.0, -30.0),
                    Vec2::new(-165.0, 50.0),
                    Vec2::new(125.0, 95.0),
                ]
                .iter()
                .enumerate()
                {
                    self.creeps[idx] = AmumuCreep {
                        active: true,
                        pos_px: self.pos_px + *off,
                        facing: if off.x > 0.0 { -1.0 } else { 1.0 },
                        hp_frac: 0.62,
                        opacity: 1.0,
                        curse_timer: 2.6,
                        stun_timer: if idx == 0 { 0.4 } else { 0.0 },
                        entangled_timer: 0.0,
                        hit_flash: 0.8,
                        flinch_px: 18.0,
                    };
                }
                self.action_duration = 0.95;
                self.action_elapsed = progress * self.action_duration;
            }
            AmumuAction::ComboR => {
                self.w_active = true;
                self.w_smooth = 0.96;
                self.r_active = true;
                self.r_hit_applied = true;
                self.r_duration = 1.85;
                self.r_elapsed = progress * self.r_duration;
                self.r_origin_px = self.pos_px;
                self.q_charges = 1;
                for (idx, off) in [
                    Vec2::new(225.0, -55.0),
                    Vec2::new(-235.0, 35.0),
                    Vec2::new(145.0, 120.0),
                ]
                .iter()
                .enumerate()
                {
                    self.creeps[idx] = AmumuCreep {
                        active: true,
                        pos_px: self.pos_px + *off,
                        facing: if off.x > 0.0 { -1.0 } else { 1.0 },
                        hp_frac: 0.36,
                        opacity: 1.0,
                        curse_timer: 2.9,
                        stun_timer: 1.3,
                        entangled_timer: 1.4,
                        hit_flash: 0.75,
                        flinch_px: 22.0,
                    };
                }
                self.action_duration = 1.65;
                self.action_elapsed = progress * self.action_duration;
            }
            _ => {
                self.action_duration = 1.2;
                self.action_elapsed = progress * self.action_duration;
            }
        }
    }

    pub fn current_action(&self) -> AmumuAction {
        self.action
    }

    fn spawn_footstep(&mut self, pos_px: Vec2) {
        self.footsteps[self.footstep_cursor] = FootstepStar {
            active: true,
            pos_px,
            age: 0.0,
            seed: self.footstep_seq,
        };
        self.footstep_cursor = (self.footstep_cursor + 1) % MAX_AMUMU_FOOTSTEPS;
        self.footstep_seq = self.footstep_seq.wrapping_add(1);
    }

    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> AmumuPose {
        self.ensure_initialized(layout);

        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.45 + (settings.animation_speed as f32 - 1.0) * 0.14;
        let step_dt = dt * speed_factor;
        let scale = settings.whale_scale as f32 / 100.0;

        self.time += step_dt;
        self.action_elapsed += step_dt;

        // Advance persistent E Tantrum & R Curse of the Sad Mummy waves so neither ever clips early
        if self.e_active {
            self.e_elapsed += step_dt;
            if self.e_elapsed >= self.e_duration {
                self.e_active = false;
            }
        }
        if self.r_active {
            self.r_elapsed += step_dt;
            if self.r_elapsed >= self.r_duration {
                self.r_active = false;
            }
        }

        // Advance footsteps
        for fs in &mut self.footsteps {
            if fs.active {
                fs.age += step_dt / 1.85;
                if fs.age >= 1.0 {
                    fs.active = false;
                }
            }
        }

        // Advance creep debuff timers (Passive Curse 3.0s, Stun, Entangle, flinch)
        for i in 0..MAX_AMUMU_CREEPS {
            let c = &mut self.creeps[i];
            if !c.active {
                continue;
            }
            c.curse_timer = (c.curse_timer - step_dt).max(0.0);
            c.stun_timer = (c.stun_timer - step_dt).max(0.0);
            c.entangled_timer = (c.entangled_timer - step_dt).max(0.0);
            c.hit_flash = (c.hit_flash - step_dt * 3.0).max(0.0);
            c.flinch_px = (c.flinch_px - step_dt * 75.0).max(0.0);

            // Unstunned creeps gently shuffle or drift away while staying strictly inside arena bounds
            if c.stun_timer <= 0.01 && self.action != AmumuAction::Sulk {
                c.pos_px += self.creep_vels[i] * step_dt;
                let delta = c.pos_px - self.pos_px;
                if delta.x.abs() > ARENA_MAX_DX - 35.0 {
                    self.creep_vels[i].x = -self.creep_vels[i].x.abs() * delta.x.signum();
                }
                if delta.y.abs() > ARENA_MAX_DY - 25.0 {
                    self.creep_vels[i].y = -self.creep_vels[i].y.abs() * delta.y.signum();
                }
                c.pos_px = clamp_to_visible(c.pos_px, layout, 95.0);
                let to_amumu = self.pos_px.x - c.pos_px.x;
                c.facing = if to_amumu >= 0.0 { 1.0 } else { -1.0 };
            }
        }

        // W — Despair periodic tick: damages nearby creeps & refreshes Passive: Cursed Touch!
        if self.w_active {
            self.w_tick_accum += step_dt;
            if self.w_tick_accum >= 0.45 {
                self.w_tick_accum = 0.0;
                for c in &mut self.creeps {
                    if !c.active {
                        continue;
                    }
                    if c.pos_px.distance(self.pos_px) <= 275.0 * scale.max(0.75) {
                        let bonus = if c.curse_timer > 0.0 { 0.055 } else { 0.045 };
                        c.hp_frac = (c.hp_frac - bonus).max(0.05);
                        if c.curse_timer > 0.0 {
                            // W refreshes Curse!
                            c.curse_timer = 3.0;
                        }
                        c.hit_flash = c.hit_flash.max(0.45);
                    }
                }
            }
        }

        if self.action_elapsed >= self.action_duration {
            self.advance_state(layout);
        }

        let p = (self.action_elapsed / self.action_duration.max(0.01)).clamp(0.0, 1.0);
        let mut q_bandage_tip_px: Option<Vec2> = None;
        let mut q_latched = false;
        let mut q_pulling = false;
        let mut hop_offset = 0.0_f32;

        match self.action {
            AmumuAction::SitSad => {
                // Gentle sad sigh sway
                hop_offset = 0.0;
            }
            AmumuAction::Walk => {
                let to_target = self.walk_target_px - self.pos_px;
                let dist = to_target.length();
                if dist > 6.0 {
                    let dir = to_target / dist;
                    let step = (185.0 * step_dt).min(dist);
                    self.pos_px += dir * step;
                    self.target_yaw = dir.y.atan2(dir.x);
                    self.walk_phase += step_dt * 6.8;
                    hop_offset = (self.walk_phase).sin().abs() * 0.14;

                    let half_cycle = (self.walk_phase / PI).floor() as i32;
                    if half_cycle != self.last_step_half_cycle {
                        self.last_step_half_cycle = half_cycle;
                        let side_off = if half_cycle % 2 == 0 { -13.0 } else { 13.0 };
                        self.spawn_footstep(Vec2::new(
                            self.pos_px.x - dir.x * 12.0,
                            self.pos_px.y + 72.0 * scale + side_off * scale,
                        ));
                    }
                }
            }
            AmumuAction::ExcitedHop => {
                // Cute double hop when new creeps arrive!
                hop_offset = (p * PI * 2.0).sin().abs() * 0.34;
                if let Some(c) = self.first_active_creep() {
                    let d = c.pos_px - self.pos_px;
                    if d.length_squared() > 1.0 {
                        self.target_yaw = d.y.atan2(d.x);
                    }
                }
            }
            AmumuAction::ComboToggleW => {
                self.w_active = true;
                hop_offset = (p * PI).sin() * 0.10;
                if let Some(c) = self.first_active_creep() {
                    let d = c.pos_px - self.pos_px;
                    if d.length_squared() > 1.0 {
                        self.target_yaw = d.y.atan2(d.x);
                    }
                }
            }
            AmumuAction::ComboQ1 | AmumuAction::ComboQ2 => {
                let target_px = self.creeps[self.q_target_idx].pos_px;
                let dir = (target_px - self.q_start_px).normalize_or_zero();
                if dir.length_squared() > 0.01 {
                    self.target_yaw = dir.y.atan2(dir.x);
                }

                // 0.00..0.16: Cute windup lean back
                // 0.16..0.44: Fast glowing bandage ribbon shoots out to creep!
                // 0.44..0.52: Latch! Stun creep for 1.0s + damage + wrap rings!
                // 0.52..1.00: Amumu zips rapidly along the bandage to right beside the creep!
                if p < 0.16 {
                    self.pos_px = self.q_start_px;
                } else if p < 0.44 {
                    let t = (p - 0.16) / 0.28;
                    let ease = 1.0 - (1.0 - t).powi(3);
                    q_bandage_tip_px = Some(self.q_start_px.lerp(target_px, ease));
                } else {
                    q_latched = true;
                    q_bandage_tip_px = Some(target_px);
                    if !self.q_latched_triggered {
                        self.q_latched_triggered = true;
                        let c = &mut self.creeps[self.q_target_idx];
                        if c.active {
                            c.stun_timer = c.stun_timer.max(1.05);
                            c.entangled_timer = c.entangled_timer.max(0.95);
                            c.hp_frac = (c.hp_frac - 0.18).max(0.05);
                            c.hit_flash = 1.0;
                            c.flinch_px = 20.0;
                        }
                    }
                    if p >= 0.52 {
                        q_pulling = true;
                        let t = ((p - 0.52) / 0.48).clamp(0.0, 1.0);
                        let ease = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
                        let land_px = target_px - dir * (78.0 * scale.max(0.7));
                        self.pos_px = self.q_start_px.lerp(land_px, ease);
                        hop_offset = (t * PI).sin() * 0.22;

                        self.trail_step_timer += step_dt;
                        if self.trail_step_timer >= 0.10 {
                            self.trail_step_timer = 0.0;
                            self.spawn_footstep(self.pos_px - dir * 18.0 + Vec2::new(0.0, 48.0 * scale));
                        }
                    }
                }
            }
            AmumuAction::ComboAuto1 | AmumuAction::ComboAuto2 => {
                // Cute mummy headbutt/slap applying Passive — Cursed Touch (3.0s)!
                let target_px = self.creeps[self.q_target_idx].pos_px;
                let dir = (target_px - self.pos_px).normalize_or_zero();
                if dir.length_squared() > 0.01 {
                    self.target_yaw = dir.y.atan2(dir.x);
                }
                hop_offset = (p * PI).sin() * 0.14;
                if p >= 0.42 && !self.auto_hit_applied {
                    self.auto_hit_applied = true;
                    let c = &mut self.creeps[self.q_target_idx];
                    if c.active {
                        c.curse_timer = 3.0;
                        c.hp_frac = (c.hp_frac - 0.12).max(0.04);
                        c.hit_flash = 1.0;
                        c.flinch_px = 16.0;
                    }
                }
            }
            AmumuAction::ComboE => {
                // E — Tantrum: adorable angry stomp + radial shockwave!
                hop_offset = (p * PI * 2.0).sin().abs() * 0.18;
                if p >= 0.20 && !self.e_hit_applied {
                    self.e_hit_applied = true;
                    self.e_active = true;
                    self.e_elapsed = 0.0;
                    self.e_duration = 0.95;
                    for c in &mut self.creeps {
                        if !c.active {
                            continue;
                        }
                        if c.pos_px.distance(self.pos_px) <= 340.0 {
                            let dmg = if c.curse_timer > 0.0 { 0.22 } else { 0.17 };
                            c.hp_frac = (c.hp_frac - dmg).max(0.04);
                            c.hit_flash = 1.0;
                            c.flinch_px = 22.0;
                        }
                    }
                }
            }
            AmumuAction::ComboR => {
                // R — Curse of the Sad Mummy: massive bandage web entangles & stuns ALL creeps (1.5s) + Curse (3.0s)!
                hop_offset = if p < 0.20 {
                    (p / 0.20) * 0.34
                } else {
                    ((1.0 - (p - 0.20) / 0.22).clamp(0.0, 1.0)) * 0.34
                };
                if p >= 0.22 && !self.r_hit_applied {
                    self.r_hit_applied = true;
                    self.r_active = true;
                    self.r_elapsed = 0.0;
                    self.r_duration = 1.85;
                    self.r_origin_px = self.pos_px;
                    for c in &mut self.creeps {
                        if !c.active {
                            continue;
                        }
                        c.curse_timer = 3.0;
                        c.stun_timer = 1.55;
                        c.entangled_timer = 1.60;
                        c.hp_frac = (c.hp_frac - 0.28).max(0.04);
                        c.hit_flash = 1.0;
                        c.flinch_px = 28.0;
                    }
                }
            }
            AmumuAction::Sulk => {
                // Creeps dissolve into stardust; Amumu slumps sadly ("Come back...")
                self.w_active = false;
                for c in &mut self.creeps {
                    if c.active {
                        c.hp_frac = (c.hp_frac - step_dt * 0.5).max(0.0);
                        c.opacity = (1.0 - p * 1.35).clamp(0.0, 1.0);
                        if c.opacity <= 0.01 {
                            c.active = false;
                        }
                    }
                }
            }
        }

        self.pos_px = clamp_to_visible(self.pos_px, layout, 80.0);

        // --- Smooth Exponential Damping ---
        let blend_fast = 1.0 - (-step_dt * 10.0).exp();
        let blend_med = 1.0 - (-step_dt * 6.5).exp();

        let mut dyaw = (self.target_yaw - self.smooth_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.smooth_yaw += dyaw * blend_med;

        let target_sit = if matches!(self.action, AmumuAction::SitSad) {
            1.0
        } else if matches!(self.action, AmumuAction::Sulk) {
            0.55
        } else {
            0.0
        };
        self.smooth_sit += (target_sit - self.smooth_sit) * blend_med;

        let target_anger = if matches!(self.action, AmumuAction::ComboE)
            || (matches!(self.action, AmumuAction::ComboR) && p > 0.16 && p < 0.55)
        {
            1.0
        } else {
            0.0
        };
        self.smooth_anger += (target_anger - self.smooth_anger) * blend_fast;

        let target_lunge = if matches!(self.action, AmumuAction::ComboAuto1 | AmumuAction::ComboAuto2) {
            (p * PI).sin()
        } else {
            0.0
        };
        self.smooth_lunge += (target_lunge - self.smooth_lunge) * blend_fast;

        let target_w = if self.w_active { 1.0 } else { 0.0 };
        self.w_smooth += (target_w - self.w_smooth) * blend_med;

        let e_tantrum_progress = if self.e_active {
            Some((self.e_elapsed / self.e_duration.max(0.01)).clamp(0.0, 1.0))
        } else {
            None
        };
        let r_curse_progress = if self.r_active {
            Some((self.r_elapsed / self.r_duration.max(0.01)).clamp(0.0, 1.0))
        } else {
            None
        };

        // --- Smooth Tile Framing + Zero-Clipping Safety Invariant ---
        let virt_w = layout.bounds.width.max(320) as f32;
        let virt_h = layout.bounds.height.max(240) as f32;
        let tile_w = AMUMU_TILE_W.min(layout.bounds.width.max(64) as u32);
        let tile_h = AMUMU_TILE_H.min(layout.bounds.height.max(64) as u32);

        // Compute bounding box of Amumu + all active creeps + active Q bandage tip
        let mut min_x = self.pos_px.x;
        let mut max_x = self.pos_px.x;
        let mut min_y = self.pos_px.y;
        let mut max_y = self.pos_px.y;
        let mut any_extra = false;
        for c in &self.creeps {
            if c.active && c.opacity > 0.05 {
                min_x = min_x.min(c.pos_px.x);
                max_x = max_x.max(c.pos_px.x);
                min_y = min_y.min(c.pos_px.y);
                max_y = max_y.max(c.pos_px.y);
                any_extra = true;
            }
        }
        if let Some(tip) = q_bandage_tip_px {
            min_x = min_x.min(tip.x);
            max_x = max_x.max(tip.x);
            min_y = min_y.min(tip.y);
            max_y = max_y.max(tip.y);
            any_extra = true;
        }

        let target_focus = if any_extra {
            Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
        } else {
            self.pos_px
        };

        let focus_blend = if q_bandage_tip_px.is_some() || self.r_active {
            1.0 - (-step_dt * 16.0).exp()
        } else {
            1.0 - (-step_dt * 7.5).exp()
        };
        self.smooth_focus_px = self.smooth_focus_px.lerp(target_focus, focus_blend);

        let half_tw = tile_w as f32 * 0.5;
        let half_th = tile_h as f32 * 0.5;
        if (self.smooth_focus_px.x - min_x) > (half_tw - 190.0)
            || (max_x - self.smooth_focus_px.x) > (half_tw - 190.0)
        {
            self.smooth_focus_px.x = (min_x + max_x) * 0.5;
        }
        if (self.smooth_focus_px.y - min_y) > (half_th - 160.0)
            || (max_y - self.smooth_focus_px.y) > (half_th - 160.0)
        {
            self.smooth_focus_px.y = (min_y + max_y) * 0.5;
        }

        let tile_x = self.smooth_focus_px.x - half_tw;
        let tile_y = self.smooth_focus_px.y - half_th;
        let footstep_count = self.footsteps.iter().filter(|f| f.active).count();

        AmumuPose {
            time: self.time,
            action: self.action,
            action_progress: p,
            pos_px: self.pos_px,
            facing_yaw: self.smooth_yaw,
            hop_offset,
            sit_blend: self.smooth_sit,
            anger_blend: self.smooth_anger,
            attack_lunge: self.smooth_lunge,
            walk_phase: self.walk_phase,
            q_charges: self.q_charges,
            q_bandage_tip_px,
            q_latched,
            q_pulling,
            w_despair_alpha: self.w_smooth,
            e_tantrum_progress,
            r_curse_progress,
            r_origin_px: self.r_origin_px,
            creeps: self.creeps,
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

    fn first_active_creep(&self) -> Option<&AmumuCreep> {
        self.creeps.iter().find(|c| c.active)
    }

    fn ensure_initialized(&mut self, layout: &DisplayLayout) {
        if self.initialized {
            return;
        }
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let start_x = w * 0.35;
        let band = layout.visible_band_at(0.35);
        let start_y = band.y_center * h;
        self.pos_px = Vec2::new(start_x, start_y);
        self.smooth_focus_px = self.pos_px;
        // Start with a short cute SitSad pose (splash-art entrance!), then spawn creeps & run full combo!
        self.action = AmumuAction::SitSad;
        self.action_elapsed = 0.0;
        self.action_duration = 1.9;
        self.initialized = true;
    }

    fn spawn_creep_pack(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let dir_x = if self.pos_px.x < w * 0.5 { 1.0 } else { -1.0 };

        // Spawn 3 cute crimson creeps clustered in a safe arena so Q1 -> Auto -> E -> R -> Auto -> Q2
        // lands cleanly and never clips the 1408x960 tile!
        let offsets = [
            Vec2::new(dir_x * self.rng.range(240.0, 340.0), self.rng.range(-90.0, 60.0)),
            Vec2::new(dir_x * self.rng.range(160.0, 260.0), self.rng.range(85.0, 145.0)),
            Vec2::new(dir_x * self.rng.range(310.0, 410.0), self.rng.range(-135.0, -55.0)),
        ];

        for i in 0..MAX_AMUMU_CREEPS {
            let p = clamp_to_visible(self.pos_px + offsets[i], layout, 120.0);
            self.creeps[i] = AmumuCreep {
                active: true,
                pos_px: p,
                facing: -dir_x,
                hp_frac: 1.0,
                opacity: 1.0,
                curse_timer: 0.0,
                stun_timer: 0.0,
                entangled_timer: 0.0,
                hit_flash: 0.0,
                flinch_px: 0.0,
            };
            self.creep_vels[i] = Vec2::new(
                self.rng.range(-26.0, 26.0),
                self.rng.range(-18.0, 18.0),
            );
        }
        self.q_charges = 2;
    }

    fn advance_state(&mut self, layout: &DisplayLayout) {
        self.action_elapsed = 0.0;
        self.q_latched_triggered = false;
        self.auto_hit_applied = false;
        self.e_hit_applied = false;
        self.r_hit_applied = false;

        match self.action {
            AmumuAction::SitSad => {
                // Alternate between walking to a fresh spot across monitors and diving into a creep combo!
                if self.cycle_counter % 2 == 0 {
                    self.spawn_creep_pack(layout);
                    self.action = AmumuAction::ExcitedHop;
                    self.action_duration = 0.85;
                } else {
                    self.start_walk_across_screen(layout);
                }
                self.cycle_counter = self.cycle_counter.wrapping_add(1);
            }
            AmumuAction::Walk => {
                if self.rng.next_f32() < 0.72 {
                    self.spawn_creep_pack(layout);
                    self.action = AmumuAction::ExcitedHop;
                    self.action_duration = 0.85;
                } else {
                    self.action = AmumuAction::SitSad;
                    self.action_duration = self.rng.range(2.2, 3.0);
                }
            }
            // Iconic All-In Lockdown Combo:
            // ExcitedHop -> W -> Q1 -> Auto1 -> E -> R -> Auto2 -> Q2 -> Sulk -> Walk/SitSad
            AmumuAction::ExcitedHop => {
                self.w_active = true;
                self.w_tick_accum = 0.0;
                self.action = AmumuAction::ComboToggleW;
                self.action_duration = 0.55;
            }
            AmumuAction::ComboToggleW => {
                self.q_charges = self.q_charges.saturating_sub(1);
                self.q_start_px = self.pos_px;
                self.q_target_idx = 0;
                self.action = AmumuAction::ComboQ1;
                self.action_duration = 1.25;
            }
            AmumuAction::ComboQ1 => {
                self.action = AmumuAction::ComboAuto1;
                self.action_duration = 0.48;
            }
            AmumuAction::ComboAuto1 => {
                self.action = AmumuAction::ComboE;
                self.action_duration = 0.88;
            }
            AmumuAction::ComboE => {
                self.action = AmumuAction::ComboR;
                self.action_duration = 1.55;
            }
            AmumuAction::ComboR => {
                self.action = AmumuAction::ComboAuto2;
                self.action_duration = 0.46;
            }
            AmumuAction::ComboAuto2 => {
                // Pick the farthest active creep (e.g. creep 2 trying to flee!) for 2nd Q charge!
                let mut best_idx = 0usize;
                let mut best_dist = -1.0_f32;
                for (i, c) in self.creeps.iter().enumerate() {
                    if c.active {
                        let d = c.pos_px.distance(self.pos_px);
                        if d > best_dist {
                            best_dist = d;
                            best_idx = i;
                        }
                    }
                }
                // Give that creep a cute little panicked step away so Q2 ribbon looks awesome!
                let away = (self.creeps[best_idx].pos_px - self.pos_px).normalize_or_zero();
                let desired = self.pos_px + away * 240.0;
                self.creeps[best_idx].pos_px = clamp_to_visible(desired, layout, 120.0);

                self.q_charges = self.q_charges.saturating_sub(1);
                self.q_start_px = self.pos_px;
                self.q_target_idx = best_idx;
                self.action = AmumuAction::ComboQ2;
                self.action_duration = 1.25;
            }
            AmumuAction::ComboQ2 => {
                self.action = AmumuAction::Sulk;
                self.action_duration = 1.05;
            }
            AmumuAction::Sulk => {
                self.creeps = [AmumuCreep::default(); MAX_AMUMU_CREEPS];
                self.q_charges = 2;
                if self.rng.next_f32() < 0.55 {
                    self.start_walk_across_screen(layout);
                } else {
                    self.action = AmumuAction::SitSad;
                    self.action_duration = self.rng.range(2.2, 3.0);
                }
            }
        }
    }

    fn start_walk_across_screen(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let margin_x = 240.0_f32.min(w * 0.25);
        let dir_x = if self.pos_px.x < w * 0.35 {
            1.0
        } else if self.pos_px.x > w * 0.65 {
            -1.0
        } else if self.rng.next_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };
        let tx = (self.pos_px.x + dir_x * self.rng.range(360.0, 640.0)).clamp(margin_x, w - margin_x);
        let band = layout.visible_band_at((tx / w.max(1.0)).clamp(0.0, 1.0));
        let top = (band.y_center - band.y_half_span) * h + 180.0_f32.min(band.y_half_span * h * 0.45);
        let bot = (band.y_center + band.y_half_span) * h - 180.0_f32.min(band.y_half_span * h * 0.45);
        let ty = self.rng.range(top.min(bot), top.max(bot));

        self.walk_target_px = Vec2::new(tx, ty);
        self.action = AmumuAction::Walk;
        self.action_duration = self.rng.range(2.2, 3.2);
    }
}

fn clamp_to_visible(pos: Vec2, layout: &DisplayLayout, margin: f32) -> Vec2 {
    let w = layout.bounds.width.max(320) as f32;
    let h = layout.bounds.height.max(240) as f32;
    let x = pos.x.clamp(margin.min(w * 0.4), (w - margin).max(w * 0.6));
    let band = layout.visible_band_at((x / w).clamp(0.0, 1.0));
    let vis_top = (band.y_center - band.y_half_span) * h + margin.min(band.y_half_span * h * 0.5);
    let vis_bot = (band.y_center + band.y_half_span) * h - margin.min(band.y_half_span * h * 0.5);
    let y = pos.y.clamp(vis_top.min(vis_bot), vis_top.max(vis_bot));
    Vec2::new(x, y)
}
