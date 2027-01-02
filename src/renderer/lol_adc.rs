//! Enhanced high-detail digital holographic renderers for:
//! - **Miss Fortune (The Bounty Hunter)**: Double-rimmed pirate tricorn hat with
//!   glowing skull emblem & multi-strand sweeping plume, 7 wavy crimson-rose hair
//!   ribbons, sculpted hourglass corset bodice with golden epaulettes & flared
//!   pirate boots, ornate blunderbuss twin pistols *Shock & Awe*, Passive Love Tap
//!   Heart mark, W Strut ribbons, Q Double Up crit ricochet starburst, E Make It
//!   Rain sky portal shower, R Bullet Time 8-wave sweeping fan + ejecting shell
//!   casings, and Victory Twirl emote!
//! - **Samira (The Desert Rose)**: Fierce glowing eye + diagonal eyepatch, wild
//!   whipping ponytail, sweeping crimson-gold Desert scarf, spiked golden pauldron,
//!   X-strap Noxian harness, twin-tail desert coat, engraved notched claymore sword
//!   & desert pistol, floating holographic Style Rank (`E -> S`) medallion with
//!   blooming Desert Rose petals, melee crescent cleave, E Wild Rush afterimages,
//!   W Blade Whirl double-helix vortex, R Inferno Trigger 360° Desert Rose mandala
//!   & bullet cyclone, and Golden Noxian Coin-Toss taunt!

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use crate::animation::lol_adc::{AdcAction, AdcKind, AdcPose};
use crate::animation::physics::FastRng;
use crate::renderer::nautilus::NautilusMeshBuilder;

impl NautilusMeshBuilder {
    /// Rebuild high-detail digital holographic Miss Fortune or Samira + weapons + creeps + full VFX.
    pub fn build_adc(&mut self, pose: &AdcPose) {
        self.solid_verts.clear();
        self.solid_indices.clear();
        self.line_verts.clear();
        self.vfx_verts.clear();
        self.vfx_indices.clear();

        let tile_w = pose.tile_size.0.max(1) as f32;
        let tile_h = pose.tile_size.1.max(1) as f32;
        let aspect = tile_w / tile_h;

        let px_to_world = |px: Vec2| -> Vec2 {
            let u = (px.x - pose.tile_offset.0) / tile_w;
            let v = (px.y - pose.tile_offset.1) / tile_h;
            Vec2::new((u * 2.0 - 1.0) * aspect, 1.0 - v * 2.0)
        };

        let champ_2d = px_to_world(pose.pos_px);
        let s = 0.22 * pose.scale;
        let facing_sign = if pose.facing_yaw.cos() >= 0.0 { 1.0_f32 } else { -1.0_f32 };

        // 0. Starlight Strut / Dash Footsteps
        self.build_adc_footsteps(pose, &px_to_world, s);

        // 1. High-Detail Champion Silhouette & Weapons
        let (muzzle_l, muzzle_r, root) = match pose.kind {
            AdcKind::MissFortune => self.build_miss_fortune(pose, champ_2d, s, facing_sign),
            AdcKind::Samira => self.build_samira(pose, champ_2d, s, facing_sign),
        };

        // 2. Signature Abilities & Emotes
        match pose.kind {
            AdcKind::MissFortune => {
                if pose.strut_aura > 0.05 {
                    self.build_mf_w_strut(champ_2d, s, pose.strut_aura, pose.time);
                }
                if pose.action == AdcAction::AutoAttack {
                    if let Some(t1) = pose.q_target_1_px {
                        self.build_mf_auto_shot(muzzle_r, px_to_world(t1), s, pose.action_progress);
                    }
                }
                if pose.action == AdcAction::SkillQ {
                    if let (Some(t1), Some(t2)) = (pose.q_target_1_px, pose.q_target_2_px) {
                        self.build_mf_q_double_up(muzzle_r, px_to_world(t1), px_to_world(t2), s, pose.action_progress);
                    }
                }
                if let Some(ez) = pose.e_zone_px {
                    self.build_mf_e_make_it_rain(px_to_world(ez), s, pose.action_progress, pose.time);
                }
                if pose.action == AdcAction::SkillR {
                    let aim_world = Vec2::new(pose.r_aim_dir.x, -pose.r_aim_dir.y).normalize_or_zero();
                    self.build_mf_r_bullet_time(champ_2d, muzzle_l, muzzle_r, aim_world, s, pose.action_progress, pose.time);
                }
                if pose.action == AdcAction::SignatureEmote {
                    self.build_mf_victory_hearts(champ_2d, s, pose.action_progress, pose.time);
                }
            }
            AdcKind::Samira => {
                if pose.style_rank > 0 {
                    self.build_samira_style_rank(champ_2d + Vec2::new(0.0, 1.18 * s), s, pose.style_rank, pose.time);
                }
                if pose.action == AdcAction::AutoAttack {
                    if pose.melee_auto {
                        self.build_samira_melee_cleave(champ_2d, facing_sign, s, pose.action_progress);
                    } else if let Some(t1) = pose.q_target_1_px {
                        self.build_samira_q_flair(muzzle_r, px_to_world(t1), s, pose.action_progress);
                    }
                }
                if pose.action == AdcAction::SkillQ {
                    if let Some(t1) = pose.q_target_1_px {
                        self.build_samira_q_flair(muzzle_r, px_to_world(t1), s, pose.action_progress);
                    }
                }
                if pose.action == AdcAction::SkillW {
                    self.build_samira_w_blade_whirl(champ_2d, s, pose.action_progress, pose.time);
                }
                if pose.action == AdcAction::SkillE {
                    self.build_samira_e_wild_rush(px_to_world(pose.dash_start_px), champ_2d, s, pose.action_progress);
                }
                if pose.action == AdcAction::SkillR {
                    self.build_samira_r_inferno_trigger(champ_2d, s, pose.action_progress, pose.time);
                }
                if pose.action == AdcAction::SignatureEmote {
                    self.build_samira_coin_toss(muzzle_r.truncate(), s, pose.action_progress, pose.time);
                }
            }
        }

        // 3. Stardust Body Aura
        let palette = match pose.kind {
            AdcKind::MissFortune => [[1.00, 0.22, 0.56], [1.00, 0.86, 0.26], [0.10, 0.96, 1.00]],
            AdcKind::Samira => [[1.00, 0.18, 0.30], [1.00, 0.76, 0.18], [1.00, 0.94, 0.86]],
        };
        self.build_adc_sparks(root, s, pose.time, palette);

        // 4. Spawned Holographic Minion Creeps + MF Passive Love Tap Heart Mark!
        for (idx, creep) in pose.creeps.iter().enumerate() {
            if !creep.active || creep.opacity <= 0.01 {
                continue;
            }
            let c2d = px_to_world(creep.pos_px);
            let flinch = (creep.flinch_px / tile_h) * 2.0;
            self.build_digital_creep(c2d, flinch, 0.0, creep.facing, creep.hp_frac, creep.opacity, s * 0.54, pose.time);
            if creep.hit_flash > 0.15 {
                self.push_spark_2d(c2d + Vec2::new(0.0, flinch + 0.14 * s), 0.15 * s * creep.hit_flash, [1.0, 0.90, 0.34], 2.4, creep.hit_flash);
            }
            if pose.kind == AdcKind::MissFortune && pose.love_tap_idx == Some(idx) {
                self.build_heart_emblem(
                    c2d + Vec2::new(0.0, flinch + 0.96 * s),
                    0.18 * s * (1.0 + 0.12 * (pose.time * 7.0).sin()),
                    [1.0, 0.26, 0.62],
                    [1.0, 0.88, 0.28],
                    creep.opacity,
                );
            }
        }
    }

    /// **Miss Fortune** — Intricate holographic Pirate Captain with double-rimmed tricorn hat,
    /// glowing skull emblem, 3-strand plume, 7 wavy crimson-rose hair ribbons, hourglass corset
    /// & golden epaulettes, flared pirate boots, and twin blunderbuss pistols *Shock & Awe*!
    fn build_miss_fortune(&mut self, pose: &AdcPose, center: Vec2, s: f32, facing_sign: f32) -> (Vec3, Vec3, Mat4) {
        let mf_crimson = [1.00, 0.20, 0.50];
        let mf_magenta = [1.00, 0.38, 0.76];
        let mf_gold = [1.00, 0.86, 0.24];
        let mf_cyan = [0.08, 0.96, 1.00];
        let mf_white = [1.00, 0.96, 0.98];

        let recoil = if pose.action == AdcAction::SkillR {
            (pose.time * 42.0).sin() * 0.04
        } else {
            0.0
        };
        let bob = if pose.action == AdcAction::StrutWalk {
            (pose.walk_phase * 2.0).sin().abs() * 0.065
        } else if pose.action == AdcAction::SkillW {
            0.08 * (pose.action_progress * PI).sin()
        } else {
            (pose.time * 2.6).sin() * 0.025
        };

        let twirl = if pose.action == AdcAction::SignatureEmote {
            pose.action_progress * TAU
        } else if pose.action == AdcAction::SkillW {
            pose.action_progress * TAU
        } else {
            0.0
        };
        let base_yaw = if facing_sign > 0.0 { -0.56 } else { PI + 0.56 };
        let root = Mat4::from_translation(Vec3::new(center.x - recoil * facing_sign * s, center.y + bob * s, 0.06))
            * Mat4::from_rotation_y(base_yaw + twirl)
            * Mat4::from_scale(Vec3::splat(s));

        // 1. Sculpted Head + Confident Glowing Eyes + Iconic Wide-Brimmed Captain Tricorn Hat!
        let head = Vec3::new(0.06, 0.50, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(head), Vec3::new(0.17, 0.19, 0.16), 12, 6, mf_cyan, 0.82, 2.8);
        self.push_wire_ring(root * Mat4::from_translation(head), 0.17, 0.16, 16, mf_gold, 1.50, 0.94);
        for &side in &[-1.0_f32, 1.0_f32] {
            self.push_vfx_ellipsoid(root * Mat4::from_translation(head + Vec3::new(0.15, 0.02, side * 0.065)), Vec3::splat(0.032), 6, 4, mf_cyan, 2.2, 0.98);
        }

        // Wide Double-Rimmed Pirate Captain Tricorn Hat + Front Skull Emblem + Lush 3-Strand Plume!
        let hat_m = root * Mat4::from_translation(head + Vec3::new(-0.02, 0.17, 0.0)) * Mat4::from_rotation_z(0.15);
        self.push_holo_cylinder(hat_m, Vec3::ZERO, Vec3::new(0.0, 0.24, 0.0), 0.21, 0.16, 12, mf_crimson, 0.84, 2.7);
        self.push_wire_ring(hat_m * Mat4::from_translation(Vec3::new(0.0, 0.23, 0.0)), 0.16, 0.16, 16, mf_gold, 1.75, 0.98);
        self.push_wire_ring(hat_m * Mat4::from_translation(Vec3::new(0.0, 0.04, 0.0)), 0.21, 0.20, 16, mf_gold, 1.65, 0.96);
        // Tiny glowing golden pirate medallion / skull-diamond on the front hat crown!
        let emb_m = hat_m * Mat4::from_translation(Vec3::new(0.20, 0.13, 0.0)) * Mat4::from_rotation_y(PI * 0.5);
        self.push_wire_circle_xy(emb_m, 0.055, 6, mf_gold, 2.1, 0.98);
        self.push_line_xform(emb_m, Vec3::new(-0.08, -0.05, 0.0), Vec3::new(0.08, 0.05, 0.0), mf_white, 1.8, 0.95);
        self.push_line_xform(emb_m, Vec3::new(-0.08, 0.05, 0.0), Vec3::new(0.08, -0.05, 0.0), mf_white, 1.8, 0.95);

        let brim_pts = [
            Vec3::new(0.50, 0.10, 0.0),
            Vec3::new(0.18, -0.02, 0.36),
            Vec3::new(-0.30, 0.16, 0.46),
            Vec3::new(-0.38, 0.04, 0.0),
            Vec3::new(-0.30, 0.16, -0.46),
            Vec3::new(0.18, -0.02, -0.36),
        ];
        for i in 0..brim_pts.len() {
            let a = brim_pts[i];
            let b = brim_pts[(i + 1) % brim_pts.len()];
            self.push_holo_quad(hat_m, a, b, b * 0.58, a * 0.58, mf_crimson, 0.42);
            self.push_line_xform(hat_m, a, b, mf_gold, 2.0, 0.98);
            self.push_line_xform(hat_m, a * 0.86, b * 0.86, mf_crimson, 1.6, 0.92);
        }
        // Lush 3-strand sweeping feather plume
        for (p_idx, &(dy, dz, col)) in [(0.04_f32, 0.0_f32, mf_white), (0.0, -0.06, mf_crimson), (-0.04, 0.05, mf_cyan)].iter().enumerate() {
            let mut fp = Vec3::new(-0.14, 0.22 + dy, -0.08 + dz);
            for k in 1..=6 {
                let u = k as f32 / 6.0;
                let wave = (pose.time * 4.8 - u * 2.6 + p_idx as f32).sin() * 0.07 * u;
                let cur = Vec3::new(-0.14 - u * 0.58, 0.22 + dy + (u * PI).sin() * 0.28 + wave, -0.08 + dz - u * 0.20);
                self.push_line_xform(hat_m, fp, cur, col, 1.85, 0.96);
                fp = cur;
            }
        }

        // 7 Flowing Wavy Crimson-Rose-Gold Hair Ribbons billowing behind her!
        for h_i in 0..7 {
            let frac = (h_i as f32 / 6.0) * 2.0 - 1.0;
            let hz = frac * 0.20;
            let mut hp = head + Vec3::new(-0.14, -0.02, hz);
            for k in 1..=7 {
                let u = k as f32 / 7.0;
                let sw = (pose.time * 5.2 - u * 3.4 + h_i as f32 * 0.9).sin() * 0.10 * u;
                let cur = head + Vec3::new(-0.14 - u * 0.62, -0.02 - u * 0.66 + sw, hz * (1.0 + u * 0.95));
                let col = if h_i % 3 == 0 { mf_magenta } else if h_i % 3 == 1 { mf_crimson } else { mf_gold };
                self.push_line_xform(root, hp, cur, col, 1.65, 0.92 * (1.0 - u * 0.2));
                hp = cur;
            }
        }

        // 2. Sculpted Hourglass Corsair Bodice + Golden Corset Lacing + High Collar + Epaulettes!
        self.push_holo_cylinder(root, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.03, 0.04, 0.0), 0.14, 0.19, 12, mf_crimson, 0.80, 2.8);
        self.push_holo_cylinder(root, Vec3::new(0.03, 0.04, 0.0), Vec3::new(0.04, 0.28, 0.0), 0.19, 0.25, 12, mf_cyan, 0.80, 2.8);
        // Ruffled captain collar + cinched golden waist belt
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.04, 0.28, 0.0)), 0.25, 0.21, 16, mf_white, 1.75, 0.96);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.02, 0.04, 0.0)), 0.17, 0.15, 16, mf_gold, 1.85, 0.98);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.0, -0.14, 0.0)), 0.19, 0.17, 16, mf_gold, 1.80, 0.96);
        // Crisscross golden corset lacing down torso front
        for k in 0..3 {
            let y0 = -0.10 + k as f32 * 0.11;
            self.push_line_xform(root, Vec3::new(0.18, y0, -0.07), Vec3::new(0.20, y0 + 0.09, 0.07), mf_gold, 1.55, 0.94);
            self.push_line_xform(root, Vec3::new(0.18, y0, 0.07), Vec3::new(0.20, y0 + 0.09, -0.07), mf_gold, 1.55, 0.94);
        }
        // Golden Pirate Shoulder Epaulettes + Flowing Coat-Tail Skirt Panels
        for &side in &[-1.0_f32, 1.0_f32] {
            let ep = Vec3::new(0.03, 0.26, side * 0.26);
            self.push_wire_ring(root * Mat4::from_translation(ep), 0.11, 0.11, 10, mf_gold, 1.85, 0.98);
            for t in -1..=1 {
                let a = Vec3::new(ep.x + t as f32 * 0.04, ep.y, ep.z + side * 0.06);
                self.push_line_xform(root, a, a + Vec3::new(0.0, -0.12, side * 0.02), mf_gold, 1.5, 0.90);
            }
        }
        for k in 0..10 {
            let a = (k as f32 / 10.0) * TAU;
            let p0 = Vec3::new(a.cos() * 0.19, -0.14, a.sin() * 0.17);
            let p1 = Vec3::new(a.cos() * 0.38 - 0.12, -0.60, a.sin() * 0.34);
            self.push_line_xform(root, p0, p1, if k % 2 == 0 { mf_crimson } else { mf_cyan }, 1.50, 0.90);
        }
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(-0.10, -0.58, 0.0)), 0.36, 0.32, 18, mf_gold, 1.65, 0.94);

        // 3. Arms + Twin Ornate Blunderbuss Flintlock Pistols ("Shock & Awe")!
        let aiming = matches!(pose.action, AdcAction::AutoAttack | AdcAction::SkillQ | AdcAction::SkillR | AdcAction::SkillE);
        let mut muzzle_l = Vec3::new(center.x + facing_sign * 0.55 * s, center.y + 0.15 * s, 0.10);
        let mut muzzle_r = muzzle_l;

        for &side in &[-1.0_f32, 1.0_f32] {
            let sh = Vec3::new(0.02, 0.24, side * 0.26);
            let (elbow, hand) = if pose.action == AdcAction::SkillE && side > 0.0 {
                // Firing E Make It Rain flare skyward!
                (sh + Vec3::new(0.14, 0.20, side * 0.08), sh + Vec3::new(0.24, 0.46, side * 0.06))
            } else if aiming {
                (sh + Vec3::new(0.25, -0.02, side * 0.04), sh + Vec3::new(0.52, 0.03, side * 0.02))
            } else {
                let sw = pose.walk_phase.sin() * 0.18 * side;
                (sh + Vec3::new(0.10 + sw, -0.18, side * 0.08), sh + Vec3::new(0.30 + sw, -0.08, side * 0.04))
            };
            self.push_wire_limb(root, sh, elbow, 0.062, 0.052, mf_cyan, mf_gold, 1.40);
            self.push_wire_limb(root, elbow, hand, 0.052, 0.058, mf_cyan, mf_crimson, 1.45);

            // Ornate Flared-Muzzle Blunderbuss Pistol Shock & Awe!
            let gun_dir = if pose.action == AdcAction::SkillE && side > 0.0 {
                Vec3::new(0.30, 0.95, 0.0).normalize()
            } else {
                Vec3::new(0.98, 0.16, 0.0).normalize()
            };
            let barrel_mid = hand + gun_dir * 0.26;
            let barrel_tip = hand + gun_dir * 0.44;
            let grip = hand + Vec3::new(-0.09, -0.13, 0.0);
            self.push_wire_limb(root, hand, barrel_mid, 0.052, 0.060, mf_gold, mf_crimson, 1.85);
            self.push_wire_limb(root, barrel_mid, barrel_tip, 0.060, 0.105, mf_crimson, mf_gold, 1.95);
            self.push_line_xform(root, hand, grip, mf_gold, 1.75, 0.96);
            // Glowing cyan-gold flintlock chamber spark
            let mw = (root * barrel_tip.extend(1.0)).truncate();
            self.push_spark_2d(mw.truncate(), 0.036 * s, mf_gold, 2.3, 0.98);
            if side < 0.0 {
                muzzle_l = mw;
            } else {
                muzzle_r = mw;
            }
        }

        // 4. Flared Thigh-High Pirate Boots with Golden Cuffs!
        let stride = if pose.action == AdcAction::StrutWalk { pose.walk_phase.sin() * 0.32 } else { 0.0 };
        let stance_x = if pose.action == AdcAction::SkillR { 0.14 } else { 0.0 };
        for &(side, ph) in &[(-1.0_f32, stride), (1.0_f32, -stride)] {
            let hip = Vec3::new(0.0, -0.18, side * 0.12);
            let knee = hip + Vec3::new(ph * 0.22 + side * stance_x, -0.34, side * 0.02);
            let boot = knee + Vec3::new(ph * 0.18 + side * stance_x, -0.38, side * 0.02);
            self.push_wire_limb(root, hip, knee, 0.078, 0.062, mf_cyan, mf_crimson, 1.40);
            self.push_wire_ring(root * Mat4::from_translation(knee), 0.088, 0.088, 10, mf_gold, 1.75, 0.96);
            self.push_wire_limb(root, knee, boot, 0.072, 0.088, mf_crimson, mf_gold, 1.55);
        }

        (muzzle_l, muzzle_r, root)
    }

    /// **Samira** — Fierce Desert Rose with spiked golden pauldron, X-strap Noxian harness,
    /// eyepatch & blazing amber eye, whipping crimson ponytail, sweeping twin-tail desert coat
    /// & scarf, broad notched claymore sword, and blazing desert pistol!
    fn build_samira(&mut self, pose: &AdcPose, center: Vec2, s: f32, facing_sign: f32) -> (Vec3, Vec3, Mat4) {
        let sam_red = [1.00, 0.16, 0.28];
        let sam_gold = [1.00, 0.78, 0.18];
        let sam_cyan = [0.10, 0.94, 1.00];
        let sam_white = [1.00, 0.96, 0.92];

        let spin_yaw = match pose.action {
            AdcAction::SkillW => pose.time * 17.0,
            AdcAction::SkillR => pose.time * 24.0,
            _ => if facing_sign > 0.0 { -0.54 } else { PI + 0.54 },
        };
        let dash_lean = if pose.action == AdcAction::SkillE { 0.44 * facing_sign } else { 0.0 };
        let levitate = if pose.action == AdcAction::SkillR {
            0.14 + (pose.time * 10.0).sin() * 0.04
        } else if pose.action == AdcAction::StrutWalk {
            (pose.walk_phase * 2.0).sin().abs() * 0.06
        } else {
            0.02
        };

        let root = Mat4::from_translation(Vec3::new(center.x, center.y + levitate * s, 0.06))
            * Mat4::from_rotation_z(-dash_lean)
            * Mat4::from_rotation_y(spin_yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // 1. Head + Fierce Glowing Eye + Bold Diagonal Eyepatch + Wild Whipping Ponytail!
        let head = Vec3::new(0.06, 0.50, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(head), Vec3::new(0.17, 0.19, 0.16), 12, 6, sam_red, 0.84, 2.8);
        self.push_wire_ring(root * Mat4::from_translation(head), 0.17, 0.16, 16, sam_gold, 1.60, 0.95);
        self.push_vfx_ellipsoid(root * Mat4::from_translation(head + Vec3::new(0.15, 0.02, 0.065)), Vec3::splat(0.038), 6, 4, sam_gold, 2.4, 0.98);
        self.push_line_xform(root, head + Vec3::new(0.15, 0.11, -0.15), head + Vec3::new(0.15, -0.07, 0.03), sam_red, 2.1, 0.98);
        self.push_wire_circle_xy(
            root * Mat4::from_translation(head + Vec3::new(0.15, 0.02, -0.065)) * Mat4::from_rotation_y(PI * 0.5),
            0.052,
            8,
            sam_gold,
            1.8,
            0.96,
        );
        // Wild High Whipping Ponytail (3 crimson-white dynamic strands)
        for (pi, &dz) in [-0.06_f32, 0.0, 0.06].iter().enumerate() {
            let mut hp = head + Vec3::new(-0.14, 0.10, dz);
            for k in 1..=6 {
                let u = k as f32 / 6.0;
                let whip = (pose.time * 7.2 - u * 3.8 + pi as f32).sin() * 0.11 * u;
                let cur = head + Vec3::new(-0.14 - u * 0.58, 0.10 + (u * PI).sin() * 0.14 - u * 0.36 + whip, dz * (1.0 + u * 1.4));
                self.push_line_xform(root, hp, cur, if pi == 1 { sam_white } else { sam_red }, 1.75, 0.94);
                hp = cur;
            }
        }

        // Sweeping Layered Desert Rose Scarf + Twin-Tail Mercenary Coat!
        let mut sp = Vec3::new(-0.08, 0.30, -0.12);
        for k in 1..=8 {
            let u = k as f32 / 8.0;
            let wave = (pose.time * 6.8 - u * 3.8).sin() * 0.14 * u;
            let cur = Vec3::new(-0.08 - u * 0.84, 0.30 - u * 0.24 + wave, -0.12 - u * 0.26);
            self.push_holo_quad(root, sp, cur, cur + Vec3::new(0.0, -0.09, 0.0), sp + Vec3::new(0.0, -0.09, 0.0), sam_red, 0.44);
            self.push_line_xform(root, sp, cur, sam_red, 1.85, 0.96 * (1.0 - u * 0.18));
            self.push_line_xform(root, sp + Vec3::new(0.0, -0.09, 0.0), cur + Vec3::new(0.0, -0.09, 0.0), sam_gold, 1.60, 0.92 * (1.0 - u * 0.18));
            sp = cur;
        }

        // 2. Agile Noxian Armor Torso + Spiked Golden Pauldron + X-Strap Chest Harness + Coat Tails!
        self.push_holo_cylinder(root, Vec3::new(0.0, -0.16, 0.0), Vec3::new(0.04, 0.30, 0.0), 0.17, 0.25, 12, sam_red, 0.80, 2.9);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.04, 0.26, 0.0)), 0.25, 0.22, 16, sam_gold, 1.80, 0.96);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.0, -0.14, 0.0)), 0.19, 0.17, 16, sam_gold, 1.85, 0.98);
        // X-strap chest harness
        self.push_line_xform(root, Vec3::new(0.20, 0.24, -0.16), Vec3::new(0.18, -0.14, 0.16), sam_gold, 1.85, 0.96);
        self.push_line_xform(root, Vec3::new(0.20, 0.24, 0.16), Vec3::new(0.18, -0.14, -0.16), sam_gold, 1.85, 0.96);
        // Spiked Noxian Golden Shoulder Pauldron on sword shoulder
        let paul = Vec3::new(0.02, 0.28, -0.30);
        self.push_holo_ellipsoid(root * Mat4::from_translation(paul), Vec3::new(0.16, 0.13, 0.16), 10, 6, sam_gold, 0.82, 2.6);
        self.push_wire_ring(root * Mat4::from_translation(paul), 0.16, 0.16, 12, sam_gold, 1.85, 0.98);
        self.push_line_xform(root, paul + Vec3::new(0.0, 0.08, -0.06), paul + Vec3::new(-0.10, 0.26, -0.18), sam_white, 2.0, 0.98);
        // Fluttering twin-tail desert coat
        for &side in &[-1.0_f32, 1.0_f32] {
            let mut cp = Vec3::new(-0.14, -0.14, side * 0.16);
            for k in 1..=5 {
                let u = k as f32 / 5.0;
                let w = (pose.time * 5.8 - u * 3.0 + side).sin() * 0.08 * u;
                let cur = Vec3::new(-0.14 - u * 0.36, -0.14 - u * 0.56 + w, side * (0.16 + u * 0.20));
                self.push_line_xform(root, cp, cur, sam_red, 1.65, 0.92);
                cp = cur;
            }
        }

        // 3. Arms + HUGE Engraved Notched Noxian Claymore Sword + Blazing Desert Pistol!
        let sh_l = Vec3::new(0.02, 0.24, -0.26);
        let el_l = sh_l + Vec3::new(0.24, -0.08, -0.15);
        let hd_l = el_l + Vec3::new(0.26, 0.06, -0.12);
        self.push_wire_limb(root, sh_l, el_l, 0.066, 0.056, sam_red, sam_gold, 1.45);
        self.push_wire_limb(root, el_l, hd_l, 0.056, 0.062, sam_gold, sam_red, 1.50);

        let sw_dir = if matches!(pose.action, AdcAction::SkillW | AdcAction::SkillE | AdcAction::SkillR)
            || (pose.action == AdcAction::AutoAttack && pose.melee_auto)
        {
            Vec3::new(0.96, 0.16, -0.28).normalize()
        } else {
            Vec3::new(-0.32, 0.88, -0.34).normalize()
        };
        let blade_mid = hd_l + sw_dir * 0.65;
        let blade_tip = hd_l + sw_dir * 1.32;
        let perp = sw_dir.cross(Vec3::Z).normalize_or_zero() * 0.14;
        // Horned Noxian Crossguard + Broad Notched Double-Edged Holographic Claymore!
        self.push_line_xform(root, hd_l + perp * 1.9, hd_l - perp * 1.9, sam_gold, 2.1, 0.98);
        self.push_holo_quad(root, hd_l + perp, blade_mid + perp * 1.15, blade_mid - perp * 0.85, hd_l - perp, sam_red, 0.48);
        self.push_holo_quad(root, blade_mid + perp * 1.15, blade_tip, blade_tip, blade_mid - perp * 0.85, sam_gold, 0.44);
        self.push_line_xform(root, hd_l + perp, blade_mid + perp * 1.15, sam_white, 2.1, 0.98);
        self.push_line_xform(root, blade_mid + perp * 1.15, blade_tip, sam_white, 2.2, 0.98);
        self.push_line_xform(root, hd_l - perp, blade_mid - perp * 0.85, sam_gold, 1.9, 0.96);
        self.push_line_xform(root, blade_mid - perp * 0.85, blade_tip, sam_red, 1.95, 0.96);
        self.push_line_xform(root, hd_l, blade_tip, sam_gold, 1.65, 0.92); // glowing center fuller groove

        // Right arm + Ornate Desert Pistol
        let sh_r = Vec3::new(0.02, 0.24, 0.26);
        let el_r = sh_r + Vec3::new(0.25, -0.02, 0.06);
        let hd_r = el_r + Vec3::new(0.28, 0.04, 0.02);
        self.push_wire_limb(root, sh_r, el_r, 0.066, 0.056, sam_red, sam_gold, 1.45);
        self.push_wire_limb(root, el_r, hd_r, 0.056, 0.062, sam_gold, sam_red, 1.50);
        let gun_tip = hd_r + Vec3::new(0.36, 0.05, 0.0);
        self.push_wire_limb(root, hd_r, gun_tip, 0.052, 0.068, sam_gold, sam_red, 1.85);
        let muzzle_r = (root * gun_tip.extend(1.0)).truncate();
        let muzzle_l = (root * blade_tip.extend(1.0)).truncate();
        self.push_spark_2d(muzzle_r.truncate(), 0.034 * s, sam_gold, 2.3, 0.98);
        self.push_spark_2d(muzzle_l.truncate(), 0.030 * s, sam_white, 2.2, 0.95);

        // 4. Agile Armored Legs & Boots
        let stride = if pose.action == AdcAction::StrutWalk { pose.walk_phase.sin() * 0.34 } else { 0.0 };
        for &(side, ph) in &[(-1.0_f32, stride), (1.0_f32, -stride)] {
            let hip = Vec3::new(0.0, -0.18, side * 0.13);
            let knee = hip + Vec3::new(ph * 0.26, -0.34, 0.0);
            let boot = knee + Vec3::new(ph * 0.22, -0.38, 0.0);
            self.push_wire_limb(root, hip, knee, 0.082, 0.064, sam_red, sam_cyan, 1.40);
            self.push_wire_ring(root * Mat4::from_translation(knee), 0.082, 0.082, 10, sam_gold, 1.7, 0.95);
            self.push_wire_limb(root, knee, boot, 0.072, 0.088, sam_gold, sam_red, 1.55);
        }

        (muzzle_l, muzzle_r, root)
    }

    /// Glowing geometric Heart emblem (Miss Fortune Passive Love Tap & W Strut / Victory Twirl!).
    fn build_heart_emblem(&mut self, center: Vec2, r: f32, col_outer: [f32; 3], col_inner: [f32; 3], alpha: f32) {
        let pts = [
            Vec2::new(0.0, -r * 0.95),
            Vec2::new(r * 0.95, 0.05 * r),
            Vec2::new(r * 0.65, r * 0.72),
            Vec2::new(0.0, r * 0.32),
            Vec2::new(-r * 0.65, r * 0.72),
            Vec2::new(-r * 0.95, 0.05 * r),
        ];
        for i in 0..pts.len() {
            let a = center + pts[i];
            let b = center + pts[(i + 1) % pts.len()];
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(a.x, a.y, 0.24), Vec3::new(b.x, b.y, 0.24), col_outer, 2.3, 0.96 * alpha);
            let ai = center + pts[i] * 0.55;
            let bi = center + pts[(i + 1) % pts.len()] * 0.55;
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(ai.x, ai.y, 0.24), Vec3::new(bi.x, bi.y, 0.24), col_inner, 2.0, 0.90 * alpha);
        }
        self.push_spark_2d(center, r * 0.26, col_inner, 2.3, 0.96 * alpha);
    }

    fn build_mf_w_strut(&mut self, center: Vec2, s: f32, alpha: f32, time: f32) {
        let foot = Vec2::new(center.x, center.y - 0.74 * s);
        let rm = Mat4::from_translation(Vec3::new(foot.x, foot.y, -0.02)) * Mat4::from_scale(Vec3::new(1.0, 0.40, 1.0));
        let pulse = 0.88 + 0.12 * (time * 6.5).sin();
        self.push_wire_circle_xy(rm, 1.05 * s * pulse, 32, [1.0, 0.86, 0.24], 2.0, 0.88 * alpha);
        self.push_wire_circle_xy(rm, 0.76 * s, 26, [1.0, 0.24, 0.58], 1.85, 0.80 * alpha);
        // Swirling golden-rose ribbon trail orbiting waist
        for k in 0..8 {
            let a = time * 4.2 + (k as f32 / 8.0) * TAU;
            let sp = center + Vec2::new(a.cos() * 0.72 * s, -0.15 * s + (a * 2.0).sin() * 0.22 * s);
            self.push_spark_2d(sp, 0.022 * s, if k % 2 == 0 { [1.0, 0.88, 0.28] } else { [1.0, 0.26, 0.62] }, 2.1, 0.85 * alpha);
        }
    }

    fn build_mf_auto_shot(&mut self, muzzle: Vec3, target: Vec2, s: f32, p: f32) {
        let u = (p / 0.38).clamp(0.0, 1.0);
        let p0 = muzzle.truncate();
        let cur = p0.lerp(target, u);
        let tail = p0.lerp(target, (u - 0.34).max(0.0));
        self.push_line_xform(Mat4::IDENTITY, Vec3::new(tail.x, tail.y, 0.20), Vec3::new(cur.x, cur.y, 0.20), [1.0, 0.88, 0.26], 2.4, 0.98);
        self.push_spark_2d(cur, 0.068 * s, [1.0, 0.26, 0.58], 2.5, 0.98);
    }

    fn build_mf_q_double_up(&mut self, muzzle: Vec3, t1: Vec2, t2: Vec2, s: f32, p: f32) {
        let p0 = muzzle.truncate();
        if p < 0.55 {
            let u = (p / 0.34).clamp(0.0, 1.0);
            let cur = p0.lerp(t1, u);
            let tail = p0.lerp(t1, (u - 0.30).max(0.0));
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(tail.x, tail.y, 0.18), Vec3::new(cur.x, cur.y, 0.18), [1.0, 0.88, 0.26], 2.5, 0.98);
            self.push_spark_2d(cur, 0.072 * s, [1.0, 0.96, 0.54], 2.5, 0.98);
        }
        if p >= 0.32 {
            // Dramatic high-arc CRITICAL ricochet bolt from Creep 0 -> Creep 1!
            let u = ((p - 0.32) / 0.34).clamp(0.0, 1.0);
            let arc = (u * PI).sin() * 0.32 * s;
            let cur = t1.lerp(t2, u) + Vec2::new(0.0, arc);
            let prev_u = (u - 0.28).max(0.0);
            let tail = t1.lerp(t2, prev_u) + Vec2::new(0.0, (prev_u * PI).sin() * 0.32 * s);
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(tail.x, tail.y, 0.20), Vec3::new(cur.x, cur.y, 0.20), [1.0, 0.24, 0.56], 2.6, 0.98);
            self.push_spark_2d(cur, 0.105 * s, [1.0, 0.88, 0.24], 2.6, 0.98);
            if u > 0.80 {
                // Giant 8-point CRITICAL STRIKE Starburst at Creep 1!
                for k in 0..8 {
                    let a = (k as f32 / 8.0) * TAU;
                    let r = if k % 2 == 0 { 0.56 * s } else { 0.32 * s };
                    let pe = t2 + Vec2::new(a.cos() * r, a.sin() * r);
                    self.push_line_xform(Mat4::IDENTITY, Vec3::new(t2.x, t2.y, 0.22), Vec3::new(pe.x, pe.y, 0.22), [1.0, 0.88, 0.24], 2.5, 0.98);
                }
            }
        }
    }

    fn build_mf_e_make_it_rain(&mut self, zone: Vec2, s: f32, p: f32, time: f32) {
        let fade = (p * 6.0).min(1.0) * ((1.0 - p) * 5.0).min(1.0);
        let r = 1.48 * s;
        // Ground slow/impact ring + elevated glowing sky-portal ring!
        let gm = Mat4::from_translation(Vec3::new(zone.x, zone.y - 0.34 * s, 0.02)) * Mat4::from_scale(Vec3::new(1.0, 0.44, 1.0));
        self.push_wire_circle_xy(gm, r, 38, [1.0, 0.24, 0.56], 2.1, 0.94 * fade);
        self.push_wire_circle_xy(gm, r * 0.72, 30, [1.0, 0.86, 0.24], 1.85, 0.84 * fade);
        let sky_m = Mat4::from_translation(Vec3::new(zone.x, zone.y + 1.42 * s, 0.08)) * Mat4::from_scale(Vec3::new(1.0, 0.32, 1.0));
        self.push_wire_circle_xy(sky_m, r * 0.88, 32, [0.10, 0.96, 1.00], 1.9, 0.82 * fade);

        for k in 0..32 {
            let a = (k as f32 / 32.0) * TAU + k as f32 * 1.1;
            let rad = ((k % 5) as f32 * 0.20 + 0.14) * r;
            let gx = zone.x + a.cos() * rad;
            let gy = zone.y - 0.34 * s + a.sin() * rad * 0.44;
            let fall = (time * 4.2 + k as f32 * 0.17) % 1.0;
            let by = gy + (1.0 - fall) * 1.76 * s;
            let col = if k % 3 == 0 { [1.0, 0.88, 0.28] } else if k % 3 == 1 { [1.0, 0.26, 0.58] } else { [0.14, 0.96, 1.00] };
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(gx, by, 0.16), Vec3::new(gx - 0.04 * s, by + 0.24 * s, 0.16), col, 2.3, 0.94 * fade);
            if fall > 0.78 {
                self.push_spark_2d(Vec2::new(gx, gy), 0.032 * s, [1.0, 0.94, 0.50], 2.4, 0.96 * fade);
            }
        }
    }

    fn build_mf_r_bullet_time(&mut self, center: Vec2, ml: Vec3, mr: Vec3, aim: Vec2, s: f32, p: f32, time: f32) {
        let origin = ml.truncate().lerp(mr.truncate(), 0.5);
        let base_ang = aim.y.atan2(aim.x);
        let cone_half = 0.46_f32;
        let max_len = 2.95 * s;
        let fade = (p * 7.0).min(1.0) * ((1.0 - p) * 6.0).min(1.0);

        // Heroic pulsing shockwave ring under Miss Fortune's planted boots
        let bm = Mat4::from_translation(Vec3::new(center.x, center.y - 0.74 * s, 0.02)) * Mat4::from_scale(Vec3::new(1.0, 0.40, 1.0));
        self.push_wire_circle_xy(bm, (0.90 + (time * 3.0 % 1.0) * 0.65) * s, 32, [1.0, 0.86, 0.24], 2.1, 0.88 * fade);

        // Crisp double-edged holographic cone outline + range arc!
        for &sgn in &[-1.0_f32, 1.0_f32] {
            let a = base_ang + sgn * cone_half;
            let end = origin + Vec2::new(a.cos(), a.sin()) * max_len;
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(origin.x, origin.y, 0.12), Vec3::new(end.x, end.y, 0.12), [1.0, 0.24, 0.54], 1.85, 0.82 * fade);
        }
        // Curved outer cone arc
        let mut prev_arc = origin + Vec2::new((base_ang - cone_half).cos(), (base_ang - cone_half).sin()) * max_len;
        for i in 1..=14 {
            let a = base_ang - cone_half + (i as f32 / 14.0) * (cone_half * 2.0);
            let cur = origin + Vec2::new(a.cos(), a.sin()) * max_len;
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(prev_arc.x, prev_arc.y, 0.12), Vec3::new(cur.x, cur.y, 0.12), [1.0, 0.84, 0.24], 1.75, 0.72 * fade);
            prev_arc = cur;
        }

        // Blazing twin muzzle-flash starbursts + sideways ejecting glowing brass shell casings!
        for &m in &[ml.truncate(), mr.truncate()] {
            self.push_spark_2d(m, 0.11 * s * fade, [1.0, 0.94, 0.42], 2.6, 0.98 * fade);
        }
        for c in 0..5 {
            let ct = (time * 3.8 + c as f32 * 0.20) % 1.0;
            let shell = origin + Vec2::new(-aim.x * ct * 0.55 * s, (ct * PI).sin() * 0.36 * s - ct * 0.55 * s);
            self.push_spark_2d(shell, 0.018 * s, [1.0, 0.84, 0.26], 2.1, (1.0 - ct) * fade);
        }

        // 8 Rapid Streaming Waves of Blazing Golden-Crimson-Cyan Laser Bullets!
        for wave in 0..8 {
            let wt = (time * 3.8 + wave as f32 / 8.0) % 1.0;
            let dist = wt * max_len;
            for b in 0..8 {
                let frac = (b as f32 / 7.0) * 2.0 - 1.0;
                let a = base_ang + frac * cone_half + ((wave as f32 * 0.03) - 0.015);
                let dir = Vec2::new(a.cos(), a.sin());
                let head = origin + dir * (dist + 0.30 * s);
                let tail = origin + dir * dist;
                let col = if (b + wave) % 3 == 0 {
                    [1.0, 0.88, 0.24]
                } else if (b + wave) % 3 == 1 {
                    [1.0, 0.22, 0.56]
                } else {
                    [0.14, 0.96, 1.00]
                };
                self.push_line_xform(Mat4::IDENTITY, Vec3::new(tail.x, tail.y, 0.20), Vec3::new(head.x, head.y, 0.20), col, 2.5, 0.98 * fade * (1.0 - wt * 0.28));
                self.push_spark_2d(head, 0.026 * s, [1.0, 0.96, 0.68], 2.5, 0.96 * fade);
            }
        }
    }

    fn build_mf_victory_hearts(&mut self, center: Vec2, s: f32, p: f32, time: f32) {
        let fade = (p * 5.0).min(1.0) * ((1.0 - p) * 4.0).min(1.0);
        for i in 0..3 {
            let phase = (time * 1.1 + i as f32 * 0.33) % 1.0;
            let hp = center + Vec2::new((i as f32 - 1.0) * 0.58 * s + (phase * TAU).sin() * 0.14 * s, (0.55 + phase * 0.85) * s);
            self.build_heart_emblem(hp, 0.16 * s, [1.0, 0.26, 0.62], [1.0, 0.88, 0.26], fade * (1.0 - phase * 0.5));
        }
    }

    /// Samira Passive — Floating glowing holographic Style Rank (`E -> S`) medallion + blooming Desert Rose petals at `S`!
    fn build_samira_style_rank(&mut self, pos: Vec2, s: f32, rank: u8, time: f32) {
        let is_s = rank >= 6;
        let pulse = if is_s { 1.16 + 0.14 * (time * 11.0).sin() } else { 1.0 };
        let r = 0.26 * s * pulse;
        let col = if is_s { [1.0, 0.88, 0.20] } else { [1.0, 0.24, 0.34] };
        let m = Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.24));

        self.push_wire_circle_xy(m, r * 1.18, 20, col, 2.4, 0.98);
        if is_s {
            self.push_wire_circle_xy(m, r * 1.48, 24, [1.0, 0.20, 0.34], 2.3, 0.94);
            // Blooming 6-petal glowing Desert Rose halo around Style Rank S!
            for k in 0..6 {
                let a = time * 2.2 + (k as f32 / 6.0) * TAU;
                let p_in = Vec3::new(a.cos() * r * 1.18, a.sin() * r * 1.18, 0.02);
                let p_tip = Vec3::new(a.cos() * r * 1.88, a.sin() * r * 1.88, 0.02);
                let p_l = Vec3::new((a - 0.28).cos() * r * 1.48, (a - 0.28).sin() * r * 1.48, 0.02);
                let p_r = Vec3::new((a + 0.28).cos() * r * 1.48, (a + 0.28).sin() * r * 1.48, 0.02);
                self.push_line_xform(m, p_in, p_l, [1.0, 0.22, 0.38], 2.1, 0.92);
                self.push_line_xform(m, p_l, p_tip, [1.0, 0.86, 0.22], 2.2, 0.96);
                self.push_line_xform(m, p_tip, p_r, [1.0, 0.86, 0.22], 2.2, 0.96);
                self.push_line_xform(m, p_r, p_in, [1.0, 0.22, 0.38], 2.1, 0.92);
            }
        }

        let h = r * 0.68;
        let w = r * 0.48;
        let segs: &[([f32; 2], [f32; 2])] = match rank {
            1 => &[([-w, h], [w, h]), ([-w, h], [-w, -h]), ([-w, 0.0], [w * 0.7, 0.0]), ([-w, -h], [w, -h])],
            2 => &[([-w, h], [-w, -h]), ([-w, h], [w * 0.4, h]), ([w * 0.4, h], [w, 0.0]), ([w, 0.0], [w * 0.4, -h]), ([w * 0.4, -h], [-w, -h])],
            3 => &[([w, h], [-w, h]), ([-w, h], [-w, -h]), ([-w, -h], [w, -h])],
            4 => &[([-w, h], [-w, -h]), ([-w, h], [w * 0.7, h]), ([w * 0.7, h], [w * 0.7, 0.0]), ([-w, 0.0], [w, 0.0]), ([w, 0.0], [w, -h]), ([-w, -h], [w, -h])],
            5 => &[([0.0, h], [-w, -h]), ([0.0, h], [w, -h]), ([-w * 0.55, -h * 0.15], [w * 0.55, -h * 0.15])],
            _ => &[([w, h], [-w, h]), ([-w, h], [-w, 0.0]), ([-w, 0.0], [w, 0.0]), ([w, 0.0], [w, -h]), ([w, -h], [-w, -h])],
        };
        for &(a, b) in segs {
            self.push_line_xform(m, Vec3::new(a[0], a[1], 0.03), Vec3::new(b[0], b[1], 0.03), [1.0, 0.96, 0.72], 2.6, 0.98);
        }
    }

    fn build_samira_melee_cleave(&mut self, center: Vec2, facing_sign: f32, s: f32, p: f32) {
        let fade = (p * 7.0).min(1.0) * ((1.0 - p) * 4.0).min(1.0);
        let base_a = if facing_sign > 0.0 { 0.0 } else { PI };
        let r_out = 1.42 * s;
        let r_in = 0.88 * s;
        let segs = 12;
        for i in 0..segs {
            let t0 = (i as f32 / segs as f32) * 2.0 - 1.0;
            let t1 = ((i + 1) as f32 / segs as f32) * 2.0 - 1.0;
            let a0 = base_a + t0 * 1.15;
            let a1 = base_a + t1 * 1.15;
            let o0 = Vec3::new(center.x + a0.cos() * r_out, center.y + a0.sin() * r_out * 0.65, 0.20);
            let o1 = Vec3::new(center.x + a1.cos() * r_out, center.y + a1.sin() * r_out * 0.65, 0.20);
            let i0 = Vec3::new(center.x + a0.cos() * r_in, center.y + a0.sin() * r_in * 0.65, 0.20);
            let i1 = Vec3::new(center.x + a1.cos() * r_in, center.y + a1.sin() * r_in * 0.65, 0.20);
            self.push_holo_quad(Mat4::IDENTITY, o0, o1, i1, i0, [1.0, 0.22, 0.34], 0.45 * fade);
            self.push_line_xform(Mat4::IDENTITY, o0, o1, [1.0, 0.90, 0.34], 2.5, 0.98 * fade);
            self.push_line_xform(Mat4::IDENTITY, i0, i1, [1.0, 0.22, 0.34], 2.0, 0.90 * fade);
        }
    }

    fn build_samira_q_flair(&mut self, muzzle: Vec3, target: Vec2, s: f32, p: f32) {
        let u = (p / 0.38).clamp(0.0, 1.0);
        let p0 = muzzle.truncate();
        let cur = p0.lerp(target, u);
        let tail = p0.lerp(target, (u - 0.38).max(0.0));
        self.push_line_xform(Mat4::IDENTITY, Vec3::new(tail.x, tail.y, 0.20), Vec3::new(cur.x, cur.y, 0.20), [1.0, 0.84, 0.22], 2.6, 0.98);
        self.push_spark_2d(cur, 0.088 * s, [1.0, 0.24, 0.36], 2.6, 0.98);
    }

    fn build_samira_w_blade_whirl(&mut self, center: Vec2, s: f32, p: f32, time: f32) {
        let fade = (p * 7.0).min(1.0) * ((1.0 - p) * 5.0).min(1.0);
        let r = 1.62 * s;
        let m = Mat4::from_translation(Vec3::new(center.x, center.y, 0.14)) * Mat4::from_scale(Vec3::new(1.0, 0.48, 1.0));
        self.push_wire_circle_xy(m, r, 40, [1.0, 0.18, 0.32], 2.5, 0.98 * fade);
        self.push_wire_circle_xy(m, r * 0.82, 34, [1.0, 0.82, 0.22], 2.3, 0.94 * fade);
        self.push_wire_circle_xy(m, r * 1.12, 34, [0.14, 0.96, 1.00], 1.85, 0.72 * fade);
        for arc in 0..4 {
            let a0 = time * 15.0 + arc as f32 * PI * 0.5;
            for k in 0..9 {
                let t0 = a0 + k as f32 * 0.16;
                let t1 = t0 + 0.16;
                let p0 = Vec3::new(center.x + t0.cos() * r, center.y + t0.sin() * r * 0.48, 0.18);
                let p1 = Vec3::new(center.x + t1.cos() * r, center.y + t1.sin() * r * 0.48, 0.18);
                self.push_line_xform(Mat4::IDENTITY, p0, p1, [1.0, 0.94, 0.55], 2.6, 0.98 * fade);
            }
        }
    }

    fn build_samira_e_wild_rush(&mut self, start: Vec2, cur: Vec2, s: f32, p: f32) {
        let fade = (1.0 - p * 0.45).clamp(0.0, 1.0);
        let dir = (cur - start).normalize_or_zero();
        let perp = Vec2::new(-dir.y, dir.x);
        for &off in &[-0.24_f32, 0.0, 0.24] {
            let a = start + perp * (off * s);
            let b = cur + perp * (off * s);
            let col = if off == 0.0 { [1.0, 0.88, 0.24] } else { [1.0, 0.20, 0.34] };
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(a.x, a.y, 0.16), Vec3::new(b.x, b.y, 0.16), col, 2.5, 0.96 * fade);
        }
        // 3 Glowing Holographic Afterimage Ghost Diamonds trailing behind Samira's dash!
        for g in 1..=3 {
            let frac = g as f32 / 4.0;
            let gp = start.lerp(cur, frac);
            let gf = fade * frac * 0.78;
            let gm = Mat4::from_translation(Vec3::new(gp.x, gp.y, 0.10));
            self.push_wire_ellipse_xy(gm, 0.22 * s, 0.54 * s, 10, [1.0, 0.22, 0.38], 2.0, gf);
            self.push_spark_2d(gp, 0.040 * s, [1.0, 0.86, 0.28], 2.3, gf);
        }
    }

    /// Samira R — Inferno Trigger (Style Rank S!): massive 360° omnidirectional bullet cyclone
    /// + intricate glowing 12-petal Desert Rose ground mandala + swirling crimson-gold embers!
    fn build_samira_r_inferno_trigger(&mut self, center: Vec2, s: f32, p: f32, time: f32) {
        let fade = (p * 7.0).min(1.0) * ((1.0 - p) * 5.0).min(1.0);
        let max_r = 2.28 * s;
        let ground = Vec2::new(center.x, center.y - 0.56 * s);
        let gm = Mat4::from_translation(Vec3::new(ground.x, ground.y, 0.04)) * Mat4::from_scale(Vec3::new(1.0, 0.44, 1.0));

        // Triple concentric crimson-gold arena rings
        self.push_wire_circle_xy(gm, max_r, 48, [1.0, 0.18, 0.32], 2.5, 0.98 * fade);
        self.push_wire_circle_xy(gm, max_r * 0.88, 44, [1.0, 0.84, 0.22], 2.3, 0.95 * fade);
        self.push_wire_circle_xy(gm, max_r * 0.50, 32, [1.0, 0.94, 0.65], 2.1, 0.90 * fade);

        // Glowing 8-pointed Geometric Desert Rose Ground Mandala spinning beneath Samira!
        let rot = time * 1.4;
        for k in 0..8 {
            let a0 = (k as f32 / 8.0) * TAU + rot;
            let a1 = ((k + 3) as f32 / 8.0) * TAU + rot;
            let p0 = Vec3::new(ground.x + a0.cos() * max_r * 0.88, ground.y + a0.sin() * max_r * 0.88 * 0.44, 0.06);
            let p1 = Vec3::new(ground.x + a1.cos() * max_r * 0.88, ground.y + a1.sin() * max_r * 0.88 * 0.44, 0.06);
            self.push_line_xform(Mat4::IDENTITY, p0, p1, if k % 2 == 0 { [1.0, 0.22, 0.36] } else { [1.0, 0.84, 0.22] }, 2.0, 0.86 * fade);
        }

        // 24 Omnidirectional Blazing Laser-Bullets & Swirling Crimson-Gold Cyclone Sparks!
        for k in 0..24 {
            let ang = (k as f32 / 24.0) * TAU + time * 8.5;
            let wt = (time * 4.8 + k as f32 * 0.11) % 1.0;
            let d0 = wt * max_r * 0.82;
            let d1 = (d0 + 0.46 * s).min(max_r);
            let y_lift = ((k % 3) as f32 - 1.0) * 0.16 * s;
            let p0 = Vec3::new(center.x + ang.cos() * d0, center.y + y_lift + ang.sin() * d0 * 0.48, 0.20);
            let p1 = Vec3::new(center.x + ang.cos() * d1, center.y + y_lift + ang.sin() * d1 * 0.48, 0.20);
            let col = if k % 3 == 0 { [1.0, 0.88, 0.22] } else if k % 3 == 1 { [1.0, 0.20, 0.34] } else { [1.0, 0.96, 0.84] };
            self.push_line_xform(Mat4::IDENTITY, p0, p1, col, 2.5, 0.98 * fade);
            self.push_spark_2d(p1.truncate(), 0.032 * s, [1.0, 0.94, 0.56], 2.5, 0.96 * fade);
        }
    }

    /// Samira Coin-Toss Taunt: flips a spinning glowing golden Noxian coin high into the air!
    fn build_samira_coin_toss(&mut self, hand: Vec2, s: f32, p: f32, time: f32) {
        let arc = 4.0 * p * (1.0 - p);
        let coin = hand + Vec2::new(0.10 * s, arc * 1.15 * s);
        let spin_w = (time * 18.0).cos().abs().max(0.18);
        let cm = Mat4::from_translation(Vec3::new(coin.x, coin.y, 0.24));
        self.push_wire_ellipse_xy(cm, 0.11 * s * spin_w, 0.11 * s, 14, [1.0, 0.88, 0.22], 2.5, 0.98);
        self.push_spark_2d(coin, 0.055 * s, [1.0, 0.96, 0.62], 2.5, 0.98);
    }

    fn build_adc_footsteps<F>(&mut self, pose: &AdcPose, px_to_world: &F, s: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        let (c1, c2) = match pose.kind {
            AdcKind::MissFortune => ([1.00, 0.86, 0.26], [1.00, 0.24, 0.58]),
            AdcKind::Samira => ([1.00, 0.20, 0.34], [1.00, 0.78, 0.18]),
        };
        for fs in &pose.footsteps {
            if !fs.active {
                continue;
            }
            let age = fs.age.clamp(0.0, 1.0);
            let fade = (age * 8.0).min(1.0) * (1.0 - age).powf(1.4);
            if fade <= 0.01 {
                continue;
            }
            let c = px_to_world(fs.pos_px);
            let rm = Mat4::from_translation(Vec3::new(c.x, c.y, -0.02)) * Mat4::from_scale(Vec3::new(1.0, 0.40, 1.0));
            self.push_wire_circle_xy(rm, (0.12 + age * 0.42) * s, 20, c1, 1.75, 0.78 * fade);
            let sr = 0.085 * (1.0 - age * 0.45) * s;
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(c.x - sr * 1.5, c.y, 0.05), Vec3::new(c.x + sr * 1.5, c.y, 0.05), c1, 2.2, 0.94 * fade);
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(c.x, c.y - sr * 1.1, 0.05), Vec3::new(c.x, c.y + sr * 1.1, 0.05), c2, 2.2, 0.94 * fade);
            self.push_spark_2d(c, sr * 0.5, [1.0, 0.96, 0.86], 2.3, 0.96 * fade);
        }
    }

    fn build_adc_sparks(&mut self, root: Mat4, s: f32, time: f32, palette: [[f32; 3]; 3]) {
        let mut rng = FastRng::new(0x4144_4353_5041_524B);
        for i in 0..165 {
            let ang = rng.range(0.0, TAU);
            let y = rng.range(-0.92, 0.94);
            let rad = rng.range(0.24, 0.76);
            let drift = (time * rng.range(0.9, 2.4) + i as f32).sin() * 0.04;
            let local = Vec3::new(ang.cos() * rad + drift, y + drift * 0.5, ang.sin() * rad);
            let world = (root * local.extend(1.0)).truncate();
            let tw = 0.30 + 0.70 * (0.5 + 0.5 * (time * 3.8 + i as f32 * 1.7).sin());
            self.push_spark_2d(world.truncate(), rng.range(0.008, 0.019) * s, palette[i % 3], 1.9, 0.90 * tw);
        }
    }
}
