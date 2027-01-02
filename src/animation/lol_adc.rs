//! Enhanced autonomous desktop AI state machines for **Miss Fortune** and **Samira**:
//!
//! ### Miss Fortune (The Bounty Hunter)
//! Full authentic League combo on 3 spawned holographic creeps:
//! 1. **Passive — Love Tap** (`AutoTap`): Snappy pistol tap marking target with a glowing
//!    golden-rose Love Tap Heart!
//! 2. **Q — Double Up**: Blazing shot into Creep 0 ricocheting in a CRITICAL golden burst into Creep 1!
//! 3. **E — Make It Rain**: Fires flare skyward -> circular bullet-storm portal rains down on creeps!
//! 4. **W — Strut**: Graceful golden-magenta speed surge & stylish reposition!
//! 5. **R — Bullet Time**: Wide heroic stance unleashing sweeping waves of neon golden-crimson bullets!
//! 6. **Victory Twirl (`SignatureEmote`)**: Stylish pistol-spin twirl with heart sparkles before strutting across monitors!
//!
//! ### Samira (The Desert Rose)
//! Full stylish **Daredevil Impulse (`E → D → C → B → A → S`)** combo on 3 spawned creeps:
//! 1. **Auto Pistol (`E`)** -> quick ranged shot!
//! 2. **Q — Flair (`D`)** -> blazing crimson-gold piercing shot / sword cleave!
//! 3. **E — Wild Rush (`C`)** -> high-speed flaming sword dash slicing straight through creeps with afterimages!
//! 4. **Auto Sword Cleave (`B`)** -> crisp wide glowing melee crescent slash!
//! 5. **W — Blade Whirl (`A → S!`)** -> 360° twin sword-slash vortex igniting Style Rank `S`!
//! 6. **R — Inferno Trigger (`STYLE S!`)** -> 360° levitating bullet & Desert Rose cyclone obliterating all creeps!
//! 7. **Coin-Toss Taunt (`SignatureEmote`)**: Flips a glowing golden Noxian coin high into the air & catches it!

use std::f32::consts::{PI, TAU};

use glam::Vec2;

use crate::animation::amumu::AmumuCreep;
use crate::animation::nautilus::FootstepStar;
use crate::animation::physics::FastRng;
use crate::display::DisplayLayout;
use crate::settings::Settings;

pub const ADC_TILE_W: u32 = 1408;
pub const ADC_TILE_H: u32 = 960;
pub const MAX_ADC_CREEPS: usize = 3;
pub const MAX_ADC_STEPS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdcKind {
    MissFortune,
    Samira,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdcAction {
    /// Stylish patrol stride (MF Strut aura / Samira swagger) leaving starlight steps.
    StrutWalk,
    /// MF: Passive Love Tap shot / Samira: Auto pistol or melee sword cleave building Style Rank!
    AutoAttack,
    /// MF: Q Double Up (shot + critical ricochet!) / Samira: Q Flair (piercing shot / cleave).
    SkillQ,
    /// MF: W Strut power-up spin / Samira: W Blade Whirl (360° twin slash vortex!).
    SkillW,
    /// MF: E Make It Rain (sky bullet shower!) / Samira: E Wild Rush (afterimage sword dash!).
    SkillE,
    /// MF: R Bullet Time (sweeping bullet cone!) / Samira: R Inferno Trigger (Style S 360° cyclone!).
    SkillR,
    /// MF: Victory pistol-spin twirl / Samira: Golden Noxian coin-toss taunt!
    SignatureEmote,
}

/// Complete instantaneous state consumed by the digital holographic Miss Fortune & Samira renderer.
#[derive(Debug, Clone, Copy)]
pub struct AdcPose {
    pub kind: AdcKind,
    pub time: f32,
    pub action: AdcAction,
    pub action_progress: f32,
    pub pos_px: Vec2,
    /// Start pixel of Samira's E Wild Rush dash (for glowing afterimage ghosts).
    pub dash_start_px: Vec2,
    pub facing_yaw: f32,
    pub walk_phase: f32,
    /// Samira's Daredevil Impulse Style Rank (`0=None, 1=E, 2=D, 3=C, 4=B, 5=A, 6=S!`).
    pub style_rank: u8,
    /// True when Samira's `AutoAttack` is a close-range melee sword cleave (vs pistol shot).
    pub melee_auto: bool,
    /// Miss Fortune's Passive Love Tap marked creep index (`0..3`), if any.
    pub love_tap_idx: Option<usize>,
    /// MF W Strut aura intensity `[0.0, 1.0]`.
    pub strut_aura: f32,
    /// Active Q / Auto projectile targets.
    pub q_target_1_px: Option<Vec2>,
    pub q_target_2_px: Option<Vec2>,
    /// Active E center pixel (MF Make It Rain zone).
    pub e_zone_px: Option<Vec2>,
    /// Active R aim direction (MF Bullet Time cone).
    pub r_aim_dir: Vec2,
    /// Spawned holographic minion creeps.
    pub creeps: [AmumuCreep; MAX_ADC_CREEPS],
    /// Starlight walk & dash footsteps.
    pub footsteps: [FootstepStar; MAX_ADC_STEPS],
    pub footstep_count: usize,
    pub scale: f32,
    pub tile_size: (u32, u32),
    pub tile_offset: (f32, f32),
    pub tile_rect_norm: [f32; 4],
}

pub struct AdcController {
    kind: AdcKind,
    rng: FastRng,
    time: f32,
    pos_px: Vec2,
    smooth_focus_px: Vec2,
    start_px: Vec2,
    target_px: Vec2,
    target_yaw: f32,
    smooth_yaw: f32,
    walk_phase: f32,
    last_step_half: i32,
    trail_timer: f32,
    action: AdcAction,
    action_elapsed: f32,
    action_duration: f32,
    style_rank: u8,
    melee_auto: bool,
    love_tap_idx: Option<usize>,
    strut_smooth: f32,
    r_aim_dir: Vec2,
    e_zone_px: Vec2,
    hit_flag: bool,
    hit_flag_2: bool,
    creeps: [AmumuCreep; MAX_ADC_CREEPS],
    footsteps: [FootstepStar; MAX_ADC_STEPS],
    footstep_cursor: usize,
    footstep_seq: u32,
    combo_step: u32,
    initialized: bool,
}

impl AdcController {
    pub fn new(kind: AdcKind) -> Self {
        let seed = match kind {
            AdcKind::MissFortune => 0x4D49_5353_464F_5254,
            AdcKind::Samira => 0x5341_4D49_5241_5336,
        };
        Self {
            kind,
            rng: FastRng::new(seed),
            time: 0.0,
            pos_px: Vec2::new(720.0, 520.0),
            smooth_focus_px: Vec2::new(720.0, 520.0),
            start_px: Vec2::new(720.0, 520.0),
            target_px: Vec2::new(1020.0, 520.0),
            target_yaw: 0.0,
            smooth_yaw: 0.0,
            walk_phase: 0.0,
            last_step_half: 0,
            trail_timer: 0.0,
            action: AdcAction::StrutWalk,
            action_elapsed: 0.0,
            action_duration: 1.8,
            style_rank: 0,
            melee_auto: false,
            love_tap_idx: None,
            strut_smooth: 0.0,
            r_aim_dir: Vec2::X,
            e_zone_px: Vec2::new(960.0, 520.0),
            hit_flag: false,
            hit_flag_2: false,
            creeps: [AmumuCreep::default(); MAX_ADC_CREEPS],
            footsteps: [FootstepStar::default(); MAX_ADC_STEPS],
            footstep_cursor: 0,
            footstep_seq: 1,
            combo_step: 0,
            initialized: false,
        }
    }

    pub fn set_kind(&mut self, kind: AdcKind) {
        if self.kind != kind {
            self.kind = kind;
            self.initialized = false;
            self.style_rank = 0;
            self.love_tap_idx = None;
            self.creeps = [AmumuCreep::default(); MAX_ADC_CREEPS];
            self.footsteps = [FootstepStar::default(); MAX_ADC_STEPS];
        }
    }

    pub fn set_snapshot_action(
        &mut self,
        kind: AdcKind,
        action: AdcAction,
        progress: f32,
        layout: &DisplayLayout,
    ) {
        self.set_kind(kind);
        self.ensure_initialized(layout);
        let cx = layout.bounds.width as f32 * 0.5;
        let cy = layout.visible_band_at(0.5).y_center * layout.bounds.height as f32;
        self.pos_px = Vec2::new(cx - 150.0, cy);
        self.start_px = self.pos_px;
        self.target_px = Vec2::new(cx + 180.0, cy);
        self.smooth_focus_px = Vec2::new(cx, cy);
        self.target_yaw = 0.0;
        self.smooth_yaw = 0.0;
        self.action = action;
        self.action_duration = 2.0;
        self.action_elapsed = progress * self.action_duration;
        self.hit_flag = true;
        self.hit_flag_2 = true;
        self.r_aim_dir = Vec2::X;
        self.strut_smooth = if kind == AdcKind::MissFortune { 0.95 } else { 0.0 };
        self.love_tap_idx = if kind == AdcKind::MissFortune { Some(1) } else { None };
        self.melee_auto = kind == AdcKind::Samira && action == AdcAction::AutoAttack;
        self.style_rank = match (kind, action) {
            (AdcKind::Samira, AdcAction::SkillR) => 6,
            (AdcKind::Samira, AdcAction::SkillW) => 5,
            (AdcKind::Samira, AdcAction::SkillE) => 3,
            (AdcKind::Samira, AdcAction::SkillQ) => 2,
            _ => 0,
        };

        let offsets = match (kind, action) {
            (AdcKind::Samira, AdcAction::SkillW | AdcAction::SkillR) => {
                self.pos_px = Vec2::new(cx, cy);
                [Vec2::new(195.0, -48.0), Vec2::new(-195.0, 42.0), Vec2::new(130.0, 120.0)]
            }
            _ => [Vec2::new(225.0, -24.0), Vec2::new(375.0, -72.0), Vec2::new(320.0, 92.0)],
        };
        for (i, off) in offsets.iter().enumerate() {
            self.creeps[i] = AmumuCreep {
                active: true,
                pos_px: self.pos_px + *off,
                facing: if off.x >= 0.0 { -1.0 } else { 1.0 },
                hp_frac: 0.65 - i as f32 * 0.12,
                opacity: 1.0,
                hit_flash: 0.8,
                flinch_px: 14.0,
                ..Default::default()
            };
        }
        self.e_zone_px = self.pos_px + Vec2::new(290.0, 12.0);
        self.footsteps = [FootstepStar::default(); MAX_ADC_STEPS];
        for i in 0..4 {
            self.footsteps[i] = FootstepStar {
                active: true,
                pos_px: self.pos_px - Vec2::new(50.0 + i as f32 * 56.0, -76.0),
                age: (i as f32 + 1.0) * 0.18,
                seed: 700 + i as u32,
            };
        }
    }

    fn spawn_footstep(&mut self, pos_px: Vec2) {
        self.footsteps[self.footstep_cursor] = FootstepStar {
            active: true,
            pos_px,
            age: 0.0,
            seed: self.footstep_seq,
        };
        self.footstep_cursor = (self.footstep_cursor + 1) % MAX_ADC_STEPS;
        self.footstep_seq = self.footstep_seq.wrapping_add(1);
    }

    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> AdcPose {
        self.ensure_initialized(layout);

        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.45 + (settings.animation_speed as f32 - 1.0) * 0.14;
        let step_dt = dt * speed_factor;
        let scale = settings.whale_scale as f32 / 100.0;

        self.time += step_dt;
        self.action_elapsed += step_dt;

        for fs in &mut self.footsteps {
            if fs.active {
                fs.age += step_dt / 1.85;
                if fs.age >= 1.0 {
                    fs.active = false;
                }
            }
        }
        for c in &mut self.creeps {
            if c.active {
                c.hit_flash = (c.hit_flash - step_dt * 3.2).max(0.0);
                c.flinch_px = (c.flinch_px - step_dt * 80.0).max(0.0);
            }
        }

        if self.action_elapsed >= self.action_duration {
            self.advance_combo(layout);
        }

        let p = (self.action_elapsed / self.action_duration.max(0.01)).clamp(0.0, 1.0);
        let mut q_target_1_px: Option<Vec2> = None;
        let mut q_target_2_px: Option<Vec2> = None;
        let mut e_zone_px: Option<Vec2> = None;

        match self.action {
            AdcAction::StrutWalk => {
                let to_t = self.target_px - self.pos_px;
                let dist = to_t.length();
                if dist > 6.0 {
                    let dir = to_t / dist;
                    let spd = if self.kind == AdcKind::MissFortune { 235.0 } else { 220.0 };
                    self.pos_px += dir * (spd * step_dt).min(dist);
                    self.target_yaw = dir.y.atan2(dir.x);
                    self.walk_phase += step_dt * 7.2;

                    let half = (self.walk_phase / PI).floor() as i32;
                    if half != self.last_step_half {
                        self.last_step_half = half;
                        let side_off = if half % 2 == 0 { -13.0 } else { 13.0 };
                        self.spawn_footstep(Vec2::new(
                            self.pos_px.x - dir.x * 14.0,
                            self.pos_px.y + 78.0 * scale + side_off * scale,
                        ));
                    }
                }
            }
            AdcAction::AutoAttack => {
                let c0 = self.creeps[0].pos_px;
                let dir = (c0 - self.pos_px).normalize_or_zero();
                if dir.length_squared() > 0.01 {
                    self.target_yaw = dir.y.atan2(dir.x);
                }
                q_target_1_px = Some(c0);
                if p >= 0.38 && !self.hit_flag {
                    self.hit_flag = true;
                    if self.kind == AdcKind::MissFortune {
                        // Passive: Love Tap procs golden-rose heart burst!
                        self.love_tap_idx = Some(0);
                        self.creeps[0].hp_frac = (self.creeps[0].hp_frac - 0.16).max(0.10);
                        self.creeps[0].hit_flash = 1.0;
                        self.creeps[0].flinch_px = 18.0;
                    } else {
                        self.style_rank = (self.style_rank + 1).min(6);
                        if self.melee_auto {
                            for c in &mut self.creeps {
                                if c.active && c.pos_px.distance(self.pos_px) <= 220.0 {
                                    c.hp_frac = (c.hp_frac - 0.16).max(0.08);
                                    c.hit_flash = 1.0;
                                    c.flinch_px = 20.0;
                                }
                            }
                        } else {
                            self.creeps[0].hp_frac = (self.creeps[0].hp_frac - 0.14).max(0.10);
                            self.creeps[0].hit_flash = 1.0;
                            self.creeps[0].flinch_px = 16.0;
                        }
                    }
                }
            }
            AdcAction::SkillQ => {
                let c0 = self.creeps[0].pos_px;
                let c1 = self.creeps[1].pos_px;
                let dir = (c0 - self.pos_px).normalize_or_zero();
                if dir.length_squared() > 0.01 {
                    self.target_yaw = dir.y.atan2(dir.x);
                }
                q_target_1_px = Some(c0);
                if self.kind == AdcKind::MissFortune {
                    q_target_2_px = Some(c1);
                    if p >= 0.34 && !self.hit_flag {
                        self.hit_flag = true;
                        self.creeps[0].hp_frac = (self.creeps[0].hp_frac - 0.24).max(0.08);
                        self.creeps[0].hit_flash = 1.0;
                        self.creeps[0].flinch_px = 22.0;
                    }
                    if p >= 0.62 && !self.hit_flag_2 {
                        self.hit_flag_2 = true;
                        self.love_tap_idx = Some(1); // Love Tap transfers + CRITS Creep 1!
                        self.creeps[1].hp_frac = (self.creeps[1].hp_frac - 0.44).max(0.06);
                        self.creeps[1].hit_flash = 1.0;
                        self.creeps[1].flinch_px = 34.0;
                    }
                } else if p >= 0.34 && !self.hit_flag {
                    self.hit_flag = true;
                    self.style_rank = (self.style_rank + 1).min(6);
                    self.creeps[0].hp_frac = (self.creeps[0].hp_frac - 0.22).max(0.08);
                    self.creeps[0].hit_flash = 1.0;
                    self.creeps[0].flinch_px = 22.0;
                }
            }
            AdcAction::SkillW => {
                if self.kind == AdcKind::MissFortune {
                    // W — Strut speed surge + stylish step!
                    self.strut_smooth = 1.0;
                    let ease = p * p * (3.0 - 2.0 * p);
                    self.pos_px = self.start_px.lerp(self.target_px, ease);
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.11 {
                        self.trail_timer = 0.0;
                        self.spawn_footstep(self.pos_px + Vec2::new(0.0, 74.0 * scale));
                    }
                } else {
                    // Samira W — Blade Whirl 360° twin slash vortex!
                    if p >= 0.22 && !self.hit_flag {
                        self.hit_flag = true;
                        self.style_rank = (self.style_rank + 1).min(6);
                        for c in &mut self.creeps {
                            if c.active {
                                c.hp_frac = (c.hp_frac - 0.16).max(0.06);
                                c.hit_flash = 1.0;
                                c.flinch_px = 24.0;
                            }
                        }
                    }
                    if p >= 0.68 && !self.hit_flag_2 {
                        self.hit_flag_2 = true;
                        self.style_rank = 6; // Ignites Style Rank S!
                    }
                }
            }
            AdcAction::SkillE => {
                if self.kind == AdcKind::MissFortune {
                    e_zone_px = Some(self.e_zone_px);
                    let dir = (self.e_zone_px - self.pos_px).normalize_or_zero();
                    if dir.length_squared() > 0.01 {
                        self.target_yaw = dir.y.atan2(dir.x);
                    }
                    if p >= 0.28 && !self.hit_flag {
                        self.hit_flag = true;
                        for c in &mut self.creeps {
                            if c.active {
                                c.hp_frac = (c.hp_frac - 0.18).max(0.08);
                                c.hit_flash = 0.9;
                                c.flinch_px = 16.0;
                            }
                        }
                    }
                } else {
                    // Samira E — Wild Rush lightning dash straight through the creep pack!
                    let ease = 1.0 - (1.0 - p).powi(3);
                    self.pos_px = self.start_px.lerp(self.target_px, ease);
                    let dir = (self.target_px - self.start_px).normalize_or_zero();
                    if dir.length_squared() > 0.01 {
                        self.target_yaw = dir.y.atan2(dir.x);
                    }
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.055 {
                        self.trail_timer = 0.0;
                        self.spawn_footstep(self.pos_px + Vec2::new(0.0, 56.0 * scale));
                    }
                    if p >= 0.44 && !self.hit_flag {
                        self.hit_flag = true;
                        self.style_rank = (self.style_rank + 1).min(6);
                        for c in &mut self.creeps {
                            if c.active {
                                c.hp_frac = (c.hp_frac - 0.22).max(0.06);
                                c.hit_flash = 1.0;
                                c.flinch_px = 26.0;
                            }
                        }
                    }
                }
            }
            AdcAction::SkillR => {
                if self.kind == AdcKind::MissFortune {
                    self.target_yaw = self.r_aim_dir.y.atan2(self.r_aim_dir.x);
                    for c in &mut self.creeps {
                        if c.active && p > 0.14 {
                            c.hp_frac = (c.hp_frac - step_dt * 0.46).max(0.0);
                            c.hit_flash = 0.9;
                            c.flinch_px = (self.time * 26.0).sin().abs() * 18.0;
                            if p > 0.84 {
                                c.opacity = ((1.0 - p) / 0.16).clamp(0.0, 1.0);
                            }
                        }
                    }
                } else {
                    self.style_rank = 6;
                    let center = self.start_px.lerp(self.target_px, (p * 0.85).min(1.0));
                    self.pos_px = center;
                    for c in &mut self.creeps {
                        if c.active && p > 0.10 {
                            c.hp_frac = (c.hp_frac - step_dt * 0.50).max(0.0);
                            c.hit_flash = 0.92;
                            c.flinch_px = (self.time * 28.0).sin().abs() * 20.0;
                            if p > 0.84 {
                                c.opacity = ((1.0 - p) / 0.16).clamp(0.0, 1.0);
                            }
                        }
                    }
                }
            }
            AdcAction::SignatureEmote => {
                // MF victory pistol twirl / Samira golden Noxian coin flip!
                self.love_tap_idx = None;
            }
        }

        self.pos_px = clamp_to_visible(self.pos_px, layout, 88.0);

        let blend = 1.0 - (-step_dt * 9.0).exp();
        let mut dyaw = (self.target_yaw - self.smooth_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.smooth_yaw += dyaw * blend;

        let target_strut = if self.kind == AdcKind::MissFortune
            && matches!(self.action, AdcAction::StrutWalk | AdcAction::SkillW | AdcAction::SignatureEmote)
        {
            1.0
        } else {
            0.0
        };
        self.strut_smooth += (target_strut - self.strut_smooth) * blend;

        // Smooth zero-clipping tile framing
        let virt_w = layout.bounds.width.max(320) as f32;
        let virt_h = layout.bounds.height.max(240) as f32;
        let tile_w = ADC_TILE_W.min(layout.bounds.width.max(64) as u32);
        let tile_h = ADC_TILE_H.min(layout.bounds.height.max(64) as u32);

        let mut min_x = self.pos_px.x;
        let mut max_x = self.pos_px.x;
        let mut min_y = self.pos_px.y;
        let mut max_y = self.pos_px.y;
        let mut has_creeps = false;
        for c in &self.creeps {
            if c.active && c.opacity > 0.05 {
                min_x = min_x.min(c.pos_px.x);
                max_x = max_x.max(c.pos_px.x);
                min_y = min_y.min(c.pos_px.y);
                max_y = max_y.max(c.pos_px.y);
                has_creeps = true;
            }
        }
        let target_focus = if has_creeps {
            Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
        } else {
            self.pos_px
        };
        self.smooth_focus_px = self.smooth_focus_px.lerp(target_focus, 1.0 - (-step_dt * 12.0).exp());

        let half_tw = tile_w as f32 * 0.5;
        let half_th = tile_h as f32 * 0.5;
        if (self.smooth_focus_px.x - min_x) > (half_tw - 170.0)
            || (max_x - self.smooth_focus_px.x) > (half_tw - 170.0)
        {
            self.smooth_focus_px.x = (min_x + max_x) * 0.5;
        }
        if (self.smooth_focus_px.y - min_y) > (half_th - 150.0)
            || (max_y - self.smooth_focus_px.y) > (half_th - 150.0)
        {
            self.smooth_focus_px.y = (min_y + max_y) * 0.5;
        }

        let tile_x = self.smooth_focus_px.x - half_tw;
        let tile_y = self.smooth_focus_px.y - half_th;
        let footstep_count = self.footsteps.iter().filter(|f| f.active).count();

        AdcPose {
            kind: self.kind,
            time: self.time,
            action: self.action,
            action_progress: p,
            pos_px: self.pos_px,
            dash_start_px: self.start_px,
            facing_yaw: self.smooth_yaw,
            walk_phase: self.walk_phase,
            style_rank: self.style_rank,
            melee_auto: self.melee_auto,
            love_tap_idx: self.love_tap_idx,
            strut_aura: self.strut_smooth,
            q_target_1_px,
            q_target_2_px,
            e_zone_px,
            r_aim_dir: self.r_aim_dir,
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

    fn ensure_initialized(&mut self, layout: &DisplayLayout) {
        if self.initialized {
            return;
        }
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let start_x = w * 0.34;
        let band = layout.visible_band_at(0.34);
        self.pos_px = Vec2::new(start_x, band.y_center * h);
        self.smooth_focus_px = self.pos_px;
        self.start_px = self.pos_px;
        self.spawn_creeps(layout);
        self.combo_step = 0;
        self.action = AdcAction::AutoAttack;
        self.melee_auto = false;
        self.action_elapsed = 0.0;
        self.action_duration = 0.65;
        self.style_rank = if self.kind == AdcKind::Samira { 1 } else { 0 };
        self.initialized = true;
    }

    fn spawn_creeps(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let dir_x = if self.pos_px.x < w * 0.5 { 1.0 } else { -1.0 };
        self.r_aim_dir = Vec2::new(dir_x, 0.0);

        let offsets = [
            Vec2::new(dir_x * 215.0, -24.0),
            Vec2::new(dir_x * 365.0, -78.0),
            Vec2::new(dir_x * 305.0, 90.0),
        ];
        for i in 0..MAX_ADC_CREEPS {
            self.creeps[i] = AmumuCreep {
                active: true,
                pos_px: clamp_to_visible(self.pos_px + offsets[i], layout, 120.0),
                facing: -dir_x,
                hp_frac: 1.0,
                opacity: 1.0,
                ..Default::default()
            };
        }
        self.e_zone_px = (self.creeps[0].pos_px + self.creeps[1].pos_px + self.creeps[2].pos_px) / 3.0;
    }

    fn advance_combo(&mut self, layout: &DisplayLayout) {
        self.action_elapsed = 0.0;
        self.hit_flag = false;
        self.hit_flag_2 = false;
        self.start_px = self.pos_px;
        self.combo_step = (self.combo_step + 1) % 8;

        match self.kind {
            AdcKind::MissFortune => match self.combo_step {
                0 => {
                    self.spawn_creeps(layout);
                    self.love_tap_idx = None;
                    self.action = AdcAction::AutoAttack;
                    self.action_duration = 0.62;
                }
                1 => {
                    self.action = AdcAction::SkillQ;
                    self.action_duration = 1.18;
                }
                2 => {
                    self.action = AdcAction::SkillE;
                    self.action_duration = 1.55;
                }
                3 => {
                    // Stylish W Strut side-step into ideal Bullet Time angle!
                    self.target_px = clamp_to_visible(self.pos_px + Vec2::new(0.0, -48.0), layout, 110.0);
                    self.action = AdcAction::SkillW;
                    self.action_duration = 0.72;
                }
                4 => {
                    let avg = (self.creeps[0].pos_px + self.creeps[1].pos_px + self.creeps[2].pos_px) / 3.0;
                    let d = (avg - self.pos_px).normalize_or_zero();
                    if d.length_squared() > 0.01 {
                        self.r_aim_dir = d;
                    }
                    self.action = AdcAction::SkillR;
                    self.action_duration = 2.30;
                }
                5 => {
                    self.creeps = [AmumuCreep::default(); MAX_ADC_CREEPS];
                    self.action = AdcAction::SignatureEmote;
                    self.action_duration = 1.35;
                }
                _ => {
                    self.creeps = [AmumuCreep::default(); MAX_ADC_CREEPS];
                    self.start_walk(layout);
                }
            },
            AdcKind::Samira => match self.combo_step {
                0 => {
                    self.spawn_creeps(layout);
                    self.style_rank = 1; // E
                    self.melee_auto = false;
                    self.action = AdcAction::AutoAttack;
                    self.action_duration = 0.56;
                }
                1 => {
                    self.action = AdcAction::SkillQ; // -> D
                    self.action_duration = 0.78;
                }
                2 => {
                    self.target_px = (self.creeps[0].pos_px + self.creeps[2].pos_px) * 0.5;
                    self.action = AdcAction::SkillE; // Wild Rush -> C
                    self.action_duration = 0.78;
                }
                3 => {
                    self.melee_auto = true;
                    self.action = AdcAction::AutoAttack; // Melee sword cleave -> B
                    self.action_duration = 0.54;
                }
                4 => {
                    self.action = AdcAction::SkillW; // Blade Whirl -> A -> S!
                    self.action_duration = 1.05;
                }
                5 => {
                    self.style_rank = 6; // STYLE S!
                    self.target_px = (self.creeps[0].pos_px + self.creeps[1].pos_px + self.creeps[2].pos_px) / 3.0;
                    self.action = AdcAction::SkillR;
                    self.action_duration = 2.25;
                }
                6 => {
                    self.creeps = [AmumuCreep::default(); MAX_ADC_CREEPS];
                    self.style_rank = 0;
                    self.action = AdcAction::SignatureEmote; // Golden Noxian coin-toss taunt!
                    self.action_duration = 1.40;
                }
                _ => {
                    self.creeps = [AmumuCreep::default(); MAX_ADC_CREEPS];
                    self.style_rank = 0;
                    self.start_walk(layout);
                }
            },
        }
    }

    fn start_walk(&mut self, layout: &DisplayLayout) {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let dir_x = if self.pos_px.x < w * 0.35 {
            1.0
        } else if self.pos_px.x > w * 0.65 {
            -1.0
        } else if self.rng.next_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };
        let tx = (self.pos_px.x + dir_x * self.rng.range(380.0, 620.0)).clamp(200.0, (w - 200.0).max(220.0));
        let band = layout.visible_band_at((tx / w.max(1.0)).clamp(0.0, 1.0));
        let top = (band.y_center - band.y_half_span * 0.55) * h;
        let bot = (band.y_center + band.y_half_span * 0.55) * h;
        self.target_px = Vec2::new(tx, self.rng.range(top.min(bot), top.max(bot)));
        self.action = AdcAction::StrutWalk;
        self.action_duration = 2.0;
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
