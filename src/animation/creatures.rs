//! Autonomous AI state machine for the 3 bioluminescent holographic Animal
//! characters alongside the Whale:
//! - **Chuồn Chuồn (Dragonfly)**: Agile figure-8 hovers, high-speed iridescent
//!   darts across monitors, graceful water-skim tail-dips leaving glowing
//!   expanding neon ripple rings, and mid-air crystal wing-flutter rests.
//! - **Đom Đóm (Firefly)**: Hero glowing golden-chartreuse lantern firefly
//!   accompanied by 3 dancing companion wisps, rhythmic bioluminescent pulse
//!   signals (`FlashSignal`), lazy figure-8 waltzes, and warm pollen stardust.
//! - **Dế Mèn (Cricket)**: Spirited emerald-gold armored cricket performing
//!   crouch-and-launch high parabolic leaps across monitors, brisk scuttles with
//!   starlight steps, and joyful wing-rub musical chirp serenades (`Chirp`)
//!   emitting glowing soundwave rings & musical notes!

use std::f32::consts::{PI, TAU};

use glam::Vec2;

use crate::animation::nautilus::FootstepStar;
use crate::animation::physics::FastRng;
use crate::display::DisplayLayout;
use crate::settings::Settings;

pub const CREATURE_TILE_W: u32 = 1280;
pub const CREATURE_TILE_H: u32 = 864;
pub const MAX_CREATURE_TRAILS: usize = 18;
pub const MAX_COMPANIONS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatureKind {
    Dragonfly,
    Firefly,
    Cricket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatureAction {
    /// Dragonfly: agile hover / Firefly: lazy lantern cruise / Cricket: brisk scuttle.
    Roam,
    /// Dragonfly: rapid zippy dart / Firefly: figure-8 spiral waltz / Cricket: crouch + high parabolic leap!
    SpecialMove,
    /// Dragonfly: swoop water-skim tail dip with ripples / Firefly: warm bioluminescent lantern flash pulse /
    /// Cricket: joyful wing-rub musical chirp serenade with soundwaves & floating notes!
    SignatureShow,
    /// Dragonfly: delicate hover-rest wing shimmer / Firefly: gentle floating hover / Cricket: alert antennae twitch.
    Rest,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompanionWisp {
    pub offset_px: Vec2,
    pub pulse_phase: f32,
    pub size: f32,
}

/// Complete instantaneous state consumed by the digital holographic creature renderer.
#[derive(Debug, Clone, Copy)]
pub struct CreaturePose {
    pub kind: CreatureKind,
    pub time: f32,
    pub action: CreatureAction,
    pub action_progress: f32,
    pub pos_px: Vec2,
    /// Vertical parabolic jump arc height (Cricket) or gentle hover bob.
    pub jump_height_px: f32,
    /// Smoothed facing angle (`0` = right, `PI` = left).
    pub facing_yaw: f32,
    /// Pitch tilt angle in radians (nose up during launch/climb, down during skim/landing).
    pub pitch_rad: f32,
    /// High-frequency wingbeat phase (Dragonfly / Firefly) or leg/wing rub phase (Cricket).
    pub wing_phase: f32,
    /// Bioluminescent glow pulse intensity `[0.0, 1.0]` (Firefly lantern, Dragonfly shimmer, Cricket chirp).
    pub glow_pulse: f32,
    /// Crouch compression `[0.0, 1.0]` before Cricket leaps.
    pub crouch: f32,
    /// Active signature effect progress (`Some(0..1)`): water-skim ripples / lantern wave / musical chirp!
    pub signature_progress: Option<f32>,
    /// World pixel where water-skim ripple or landing ring occurred.
    pub ripple_origin_px: Vec2,
    /// Companion dancing firefly wisps (used by Firefly).
    pub companions: [CompanionWisp; MAX_COMPANIONS],
    /// Starlight footsteps / iridescent wing shimmer / golden pollen trail particles.
    pub trails: [FootstepStar; MAX_CREATURE_TRAILS],
    pub trail_count: usize,
    pub scale: f32,
    pub tile_size: (u32, u32),
    pub tile_offset: (f32, f32),
    pub tile_rect_norm: [f32; 4],
}

pub struct CreatureController {
    kind: CreatureKind,
    rng: FastRng,
    time: f32,
    pos_px: Vec2,
    smooth_focus_px: Vec2,
    start_px: Vec2,
    target_px: Vec2,
    target_yaw: f32,
    smooth_yaw: f32,
    smooth_pitch: f32,
    wing_phase: f32,
    action: CreatureAction,
    action_elapsed: f32,
    action_duration: f32,
    ripple_origin_px: Vec2,
    trail_timer: f32,
    trails: [FootstepStar; MAX_CREATURE_TRAILS],
    trail_cursor: usize,
    trail_seq: u32,
    cycle: u32,
    initialized: bool,
}

impl CreatureController {
    pub fn new(kind: CreatureKind) -> Self {
        let seed = match kind {
            CreatureKind::Dragonfly => 0x4452_4147_4F4E_464C,
            CreatureKind::Firefly => 0x4649_5245_464C_5931,
            CreatureKind::Cricket => 0x4352_4943_4B45_5432,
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
            smooth_pitch: 0.0,
            wing_phase: 0.0,
            action: CreatureAction::Roam,
            action_elapsed: 0.0,
            action_duration: 2.2,
            ripple_origin_px: Vec2::new(720.0, 520.0),
            trail_timer: 0.0,
            trails: [FootstepStar::default(); MAX_CREATURE_TRAILS],
            trail_cursor: 0,
            trail_seq: 1,
            cycle: 0,
            initialized: false,
        }
    }

    pub fn set_kind(&mut self, kind: CreatureKind) {
        if self.kind != kind {
            self.kind = kind;
            self.initialized = false;
            self.trails = [FootstepStar::default(); MAX_CREATURE_TRAILS];
        }
    }

    pub fn set_snapshot_action(
        &mut self,
        kind: CreatureKind,
        action: CreatureAction,
        progress: f32,
        layout: &DisplayLayout,
    ) {
        self.set_kind(kind);
        self.ensure_initialized(layout);
        let cx = layout.bounds.width as f32 * 0.5;
        let cy = layout.visible_band_at(0.5).y_center * layout.bounds.height as f32;
        self.pos_px = Vec2::new(cx, cy);
        self.start_px = Vec2::new(cx - 180.0, cy + 20.0);
        self.target_px = Vec2::new(cx + 220.0, cy - 20.0);
        self.smooth_focus_px = self.pos_px;
        self.ripple_origin_px = Vec2::new(cx, cy + 52.0);
        self.target_yaw = 0.0;
        self.smooth_yaw = 0.0;
        self.smooth_pitch = 0.0;
        self.action = action;
        self.action_duration = 2.0;
        self.action_elapsed = progress * self.action_duration;
        self.trails = [FootstepStar::default(); MAX_CREATURE_TRAILS];
        for i in 0..6 {
            self.trails[i] = FootstepStar {
                active: true,
                pos_px: Vec2::new(cx - 45.0 - i as f32 * 52.0, cy + 26.0 + (i as f32 * 1.1).sin() * 24.0),
                age: (i as f32 + 1.0) * 0.13,
                seed: 500 + i as u32,
            };
        }
    }

    fn spawn_trail(&mut self, pos_px: Vec2) {
        self.trails[self.trail_cursor] = FootstepStar {
            active: true,
            pos_px,
            age: 0.0,
            seed: self.trail_seq,
        };
        self.trail_cursor = (self.trail_cursor + 1) % MAX_CREATURE_TRAILS;
        self.trail_seq = self.trail_seq.wrapping_add(1);
    }

    pub fn update(&mut self, dt: f32, settings: &Settings, layout: &DisplayLayout) -> CreaturePose {
        self.ensure_initialized(layout);

        let dt = dt.clamp(0.0, 0.1);
        let speed_factor = 0.45 + (settings.animation_speed as f32 - 1.0) * 0.14;
        let step_dt = dt * speed_factor;
        let scale = settings.whale_scale as f32 / 100.0;

        self.time += step_dt;
        self.action_elapsed += step_dt;

        for tr in &mut self.trails {
            if tr.active {
                tr.age += step_dt / 1.9;
                if tr.age >= 1.0 {
                    tr.active = false;
                }
            }
        }

        if self.action_elapsed >= self.action_duration {
            self.choose_next_action(layout);
        }

        let p = (self.action_elapsed / self.action_duration.max(0.01)).clamp(0.0, 1.0);
        let mut jump_height_px = 0.0_f32;
        let mut target_pitch = 0.0_f32;
        let mut crouch = 0.0_f32;
        let mut signature_progress: Option<f32> = None;

        // Distinct wing/leg frequency per creature
        let wing_spd = match (self.kind, self.action) {
            (CreatureKind::Dragonfly, CreatureAction::Rest) => 12.0,
            (CreatureKind::Dragonfly, _) => 42.0,
            (CreatureKind::Firefly, _) => 28.0,
            (CreatureKind::Cricket, CreatureAction::SignatureShow) => 34.0,
            (CreatureKind::Cricket, CreatureAction::Roam) => 14.0,
            (CreatureKind::Cricket, _) => 4.0,
        };
        self.wing_phase += step_dt * wing_spd;

        match self.kind {
            CreatureKind::Dragonfly => match self.action {
                CreatureAction::Roam => {
                    // Graceful hovering cruise with gentle figure-8 oscillation
                    let ease = p * p * (3.0 - 2.0 * p);
                    let base = self.start_px.lerp(self.target_px, ease);
                    let fig8 = Vec2::new((self.time * 2.2).sin() * 24.0, (self.time * 4.4).sin() * 18.0);
                    let prev = self.pos_px;
                    self.pos_px = base + fig8;
                    let vel = self.pos_px - prev;
                    if vel.length_squared() > 0.2 {
                        self.target_yaw = vel.y.atan2(vel.x);
                    }
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.14 {
                        self.trail_timer = 0.0;
                        self.spawn_trail(self.pos_px);
                    }
                }
                CreatureAction::SpecialMove => {
                    // Lightning-fast agile dragonfly dart across monitors!
                    let ease = 1.0 - (1.0 - p).powi(4);
                    let prev = self.pos_px;
                    self.pos_px = self.start_px.lerp(self.target_px, ease);
                    let dir = (self.target_px - self.start_px).normalize_or_zero();
                    if dir.length_squared() > 0.01 {
                        self.target_yaw = dir.y.atan2(dir.x);
                    }
                    target_pitch = ((self.pos_px.y - prev.y) * -0.025).clamp(-0.35, 0.35);
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.06 {
                        self.trail_timer = 0.0;
                        self.spawn_trail(self.pos_px);
                    }
                }
                CreatureAction::SignatureShow => {
                    // Graceful water-skim swoop dipping tail tip to create glowing concentric ripples!
                    let ease = p * p * (3.0 - 2.0 * p);
                    let x = self.start_px.x + (self.target_px.x - self.start_px.x) * ease;
                    let dip = (p * PI).sin();
                    let y = self.start_px.y + dip * 125.0 * scale;
                    self.pos_px = Vec2::new(x, y);
                    let dir_x = (self.target_px.x - self.start_px.x).signum();
                    self.target_yaw = if dir_x >= 0.0 { 0.0 } else { PI };
                    target_pitch = (p * PI).cos() * 0.34;
                    if p >= 0.35 {
                        if (p - 0.50).abs() < 0.16 {
                            self.ripple_origin_px = Vec2::new(self.pos_px.x, self.pos_px.y + 46.0 * scale);
                        }
                        signature_progress = Some(((p - 0.35) / 0.65).clamp(0.0, 1.0));
                    }
                }
                CreatureAction::Rest => {
                    // Delicate mid-air perch with gentle vertical breathing
                    jump_height_px = (self.time * 3.0).sin() * 7.0;
                }
            },

            CreatureKind::Firefly => match self.action {
                CreatureAction::Roam => {
                    // Dreamy lazy curved floating flight across monitors
                    let ease = p * p * (3.0 - 2.0 * p);
                    let base = self.start_px.lerp(self.target_px, ease);
                    let sway = Vec2::new(
                        (self.time * 1.6).cos() * 32.0,
                        (self.time * 2.4).sin() * 38.0,
                    );
                    let prev = self.pos_px;
                    self.pos_px = base + sway;
                    let vel = self.pos_px - prev;
                    if vel.length_squared() > 0.1 {
                        self.target_yaw = vel.y.atan2(vel.x);
                    }
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.12 {
                        self.trail_timer = 0.0;
                        self.spawn_trail(self.pos_px);
                    }
                }
                CreatureAction::SpecialMove => {
                    // Graceful looping figure-8 firefly lantern waltz!
                    let center = self.start_px.lerp(self.target_px, p);
                    let ang = p * TAU * 1.5;
                    let loop_off = Vec2::new(ang.sin() * 115.0 * scale, (ang * 2.0).sin() * 58.0 * scale);
                    let prev = self.pos_px;
                    self.pos_px = center + loop_off;
                    let vel = self.pos_px - prev;
                    if vel.length_squared() > 0.1 {
                        self.target_yaw = vel.y.atan2(vel.x);
                    }
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.08 {
                        self.trail_timer = 0.0;
                        self.spawn_trail(self.pos_px);
                    }
                }
                CreatureAction::SignatureShow => {
                    // Bioluminescent Flash Signal: bright warm golden-chartreuse lantern pulse rings!
                    jump_height_px = (self.time * 3.6).sin() * 16.0;
                    self.ripple_origin_px = self.pos_px;
                    signature_progress = Some(p);
                }
                CreatureAction::Rest => {
                    jump_height_px = (self.time * 2.5).sin() * 12.0;
                }
            },

            CreatureKind::Cricket => match self.action {
                CreatureAction::Roam => {
                    // Brisk spirited cricket scuttle leaving emerald starlight footprints!
                    let dir = (self.target_px - self.start_px).normalize_or_zero();
                    self.pos_px = self.start_px.lerp(self.target_px, p);
                    if dir.length_squared() > 0.01 {
                        self.target_yaw = dir.y.atan2(dir.x);
                    }
                    jump_height_px = (self.wing_phase).sin().abs() * 10.0 * scale;
                    self.trail_timer += step_dt;
                    if self.trail_timer >= 0.16 {
                        self.trail_timer = 0.0;
                        self.spawn_trail(self.pos_px + Vec2::new(0.0, 34.0 * scale));
                    }
                }
                CreatureAction::SpecialMove => {
                    // Iconic Dế Mèn Crouch -> High Parabolic Leap -> Landing Ripple!
                    // 0.00..0.24: Crouch & charge hind legs
                    // 0.24..0.84: High graceful parabolic leap across screen!
                    // 0.84..1.00: Springy landing settle!
                    let dir = (self.target_px - self.start_px).normalize_or_zero();
                    if dir.length_squared() > 0.01 {
                        self.target_yaw = dir.y.atan2(dir.x);
                    }
                    if p < 0.24 {
                        crouch = (p / 0.24).clamp(0.0, 1.0);
                        self.pos_px = self.start_px;
                    } else if p < 0.84 {
                        let jt = ((p - 0.24) / 0.60).clamp(0.0, 1.0);
                        self.pos_px = self.start_px.lerp(self.target_px, jt);
                        let arc = 4.0 * jt * (1.0 - jt);
                        jump_height_px = arc * 225.0 * scale;
                        target_pitch = (0.5 - jt) * 0.72;
                        self.trail_timer += step_dt;
                        if self.trail_timer >= 0.07 {
                            self.trail_timer = 0.0;
                            self.spawn_trail(self.pos_px - Vec2::new(0.0, jump_height_px * 0.85));
                        }
                    } else {
                        let lt = (p - 0.84) / 0.16;
                        crouch = (1.0 - lt) * 0.55;
                        self.pos_px = self.target_px;
                        if lt < 0.15 {
                            self.spawn_trail(self.pos_px + Vec2::new(0.0, 36.0 * scale));
                        }
                    }
                }
                CreatureAction::SignatureShow => {
                    // Joyful Wing-Rub Musical Chirp Serenade (soundwave rings + floating ♪ ♫ notes!)
                    self.ripple_origin_px = self.pos_px;
                    signature_progress = Some(p);
                }
                CreatureAction::Rest => {
                    crouch = 0.10 * (self.time * 2.5).sin().abs();
                }
            },
        }

        self.pos_px = clamp_to_visible(self.pos_px, layout, 95.0);

        let blend = 1.0 - (-step_dt * 8.0).exp();
        let mut dyaw = (self.target_yaw - self.smooth_yaw) % TAU;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        self.smooth_yaw += dyaw * blend;
        self.smooth_pitch += (target_pitch - self.smooth_pitch) * blend;

        // Rhythmic bioluminescent lantern pulse
        let glow_pulse = match (self.kind, self.action) {
            (CreatureKind::Firefly, CreatureAction::SignatureShow) => {
                0.55 + 0.45 * (p * TAU * 2.0).sin().abs()
            }
            (CreatureKind::Firefly, _) => 0.45 + 0.55 * (0.5 + 0.5 * (self.time * 2.8).sin()),
            (CreatureKind::Dragonfly, _) => 0.55 + 0.45 * (0.5 + 0.5 * (self.time * 4.2).sin()),
            (CreatureKind::Cricket, CreatureAction::SignatureShow) => {
                0.6 + 0.4 * (self.time * 12.0).sin().abs()
            }
            (CreatureKind::Cricket, _) => 0.5 + 0.3 * (0.5 + 0.5 * (self.time * 2.4).sin()),
        };

        // Companion dancing wisps for Firefly
        let mut companions = [CompanionWisp::default(); MAX_COMPANIONS];
        for (i, wisp) in companions.iter_mut().enumerate() {
            let a = self.time * (1.2 + i as f32 * 0.38) + i as f32 * 2.1;
            let rx = (115.0 + i as f32 * 48.0) * scale;
            let ry = (68.0 + i as f32 * 28.0) * scale;
            wisp.offset_px = Vec2::new(a.cos() * rx, (a * 1.4).sin() * ry);
            wisp.pulse_phase = 0.35 + 0.65 * (0.5 + 0.5 * (self.time * 3.1 + i as f32 * 1.8).sin());
            wisp.size = 0.46 + (i as f32 * 0.08);
        }

        // Smooth moving tile framing (zero clipping)
        let virt_w = layout.bounds.width.max(320) as f32;
        let virt_h = layout.bounds.height.max(240) as f32;
        let tile_w = CREATURE_TILE_W.min(layout.bounds.width.max(64) as u32);
        let tile_h = CREATURE_TILE_H.min(layout.bounds.height.max(64) as u32);
        let focus_target = self.pos_px - Vec2::new(0.0, jump_height_px * 0.35);
        self.smooth_focus_px = self.smooth_focus_px.lerp(focus_target, 1.0 - (-step_dt * 12.0).exp());

        let half_tw = tile_w as f32 * 0.5;
        let half_th = tile_h as f32 * 0.5;
        if (self.smooth_focus_px.x - self.pos_px.x).abs() > (half_tw - 190.0) {
            self.smooth_focus_px.x = self.pos_px.x;
        }
        if (self.smooth_focus_px.y - (self.pos_px.y - jump_height_px)).abs() > (half_th - 150.0) {
            self.smooth_focus_px.y = self.pos_px.y - jump_height_px * 0.5;
        }

        let tile_x = self.smooth_focus_px.x - half_tw;
        let tile_y = self.smooth_focus_px.y - half_th;
        let trail_count = self.trails.iter().filter(|t| t.active).count();

        CreaturePose {
            kind: self.kind,
            time: self.time,
            action: self.action,
            action_progress: p,
            pos_px: self.pos_px,
            jump_height_px,
            facing_yaw: self.smooth_yaw,
            pitch_rad: self.smooth_pitch,
            wing_phase: self.wing_phase,
            glow_pulse,
            crouch,
            signature_progress,
            ripple_origin_px: self.ripple_origin_px,
            companions,
            trails: self.trails,
            trail_count,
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
        let start_x = w * 0.35;
        let band = layout.visible_band_at(0.35);
        let start_y = match self.kind {
            CreatureKind::Cricket => (band.y_center + band.y_half_span * 0.38) * h,
            _ => band.y_center * h,
        };
        self.pos_px = Vec2::new(start_x, start_y);
        self.smooth_focus_px = self.pos_px;
        self.start_px = self.pos_px;
        self.target_px = self.pick_target(layout, 420.0);
        self.ripple_origin_px = self.pos_px;
        self.action = CreatureAction::SpecialMove;
        self.action_elapsed = 0.0;
        self.action_duration = 1.8;
        self.initialized = true;
    }

    fn pick_target(&mut self, layout: &DisplayLayout, span: f32) -> Vec2 {
        let w = layout.bounds.width as f32;
        let h = layout.bounds.height as f32;
        let dir_x = if self.pos_px.x < w * 0.30 {
            1.0
        } else if self.pos_px.x > w * 0.70 {
            -1.0
        } else if self.rng.next_f32() < 0.5 {
            1.0
        } else {
            -1.0
        };
        let tx = (self.pos_px.x + dir_x * self.rng.range(span * 0.55, span)).clamp(140.0, (w - 140.0).max(160.0));
        let band = layout.visible_band_at((tx / w.max(1.0)).clamp(0.0, 1.0));
        let top = (band.y_center - band.y_half_span * 0.65) * h;
        let bot = (band.y_center + band.y_half_span * 0.65) * h;
        let ty = match self.kind {
            CreatureKind::Cricket => self.rng.range((band.y_center + band.y_half_span * 0.12) * h, bot.max(top + 20.0)),
            _ => self.rng.range(top.min(bot), top.max(bot)),
        };
        clamp_to_visible(Vec2::new(tx, ty), layout, 110.0)
    }

    fn choose_next_action(&mut self, layout: &DisplayLayout) {
        self.action_elapsed = 0.0;
        self.start_px = self.pos_px;
        let step = self.cycle % 4;
        self.cycle = self.cycle.wrapping_add(1);
        match step {
            0 => {
                self.action = CreatureAction::SpecialMove;
                self.target_px = self.pick_target(layout, 540.0);
                self.action_duration = match self.kind {
                    CreatureKind::Dragonfly => 1.35,
                    CreatureKind::Firefly => 2.6,
                    CreatureKind::Cricket => 1.85,
                };
            }
            1 => {
                self.action = CreatureAction::SignatureShow;
                self.target_px = self.pick_target(layout, 360.0);
                self.ripple_origin_px = self.pos_px;
                self.action_duration = match self.kind {
                    CreatureKind::Dragonfly => 2.1,
                    CreatureKind::Firefly => 2.2,
                    CreatureKind::Cricket => 2.3,
                };
            }
            2 => {
                self.action = CreatureAction::Roam;
                self.target_px = self.pick_target(layout, 480.0);
                self.action_duration = self.rng.range(2.2, 3.0);
            }
            _ => {
                self.action = CreatureAction::Rest;
                self.action_duration = self.rng.range(1.3, 1.9);
            }
        }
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
