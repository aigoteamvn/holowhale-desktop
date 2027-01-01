//! Digital holographic Amumu (The Sad Mummy) — sheer Fresnel border shell +
//! crisp neon emerald-mint mummy bandage wireframe + blazing golden-yellow sad
//! eyes + crying cyan tears + floating Egyptian runes & starfield sparks, plus
//! Passive (Cursed Touch), Q (Bandage Toss 2x), W (Despair), E (Tantrum), and
//! R (Curse of the Sad Mummy) VFX on spawned holographic minion creeps.
//!
//! Directly reuses `NautilusMeshBuilder` and its GPU buffers/pipelines so adding
//! Amumu costs ZERO extra VRAM or shaders!

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use crate::animation::amumu::{AmumuAction, AmumuCreep, AmumuPose};
use crate::animation::physics::FastRng;
use crate::renderer::nautilus::NautilusMeshBuilder;

impl NautilusMeshBuilder {
    /// Rebuild digital holographic Amumu, floating Egyptian runes, starlight
    /// footsteps, spawned creeps (with Curse marks, Stun stars & bandage wraps),
    /// and Q / W / E / R VFX into the shared GPU geometry buffers.
    pub fn build_amumu(&mut self, pose: &AmumuPose) {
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

        let amumu_2d = px_to_world(pose.pos_px);
        let s = 0.20 * pose.scale;
        let facing_sign = if pose.facing_yaw.cos() >= 0.0 { 1.0_f32 } else { -1.0_f32 };

        // 0. Glowing Starlight + Teardrop Walk Footsteps
        self.build_amumu_footsteps(pose, &px_to_world, s);

        // 1. W — Despair (Continuous Glowing Cyan Tear Pool beneath Amumu)
        if pose.w_despair_alpha > 0.01 {
            self.build_amumu_w_despair(amumu_2d, s, pose.w_despair_alpha, pose.time);
        }

        // 2. R — Curse of the Sad Mummy (Massive Egyptian-Rune Ground Mandala & Entangle Web)
        if let Some(rp) = pose.r_curse_progress {
            let r_center = px_to_world(pose.r_origin_px);
            self.build_amumu_r_curse(r_center, pose, &px_to_world, s, rp);
        }

        // 3. E — Tantrum (Radial Emerald-Cyan Anger Shockwave & Jagged Shards)
        if let Some(ep) = pose.e_tantrum_progress {
            self.build_amumu_e_tantrum(amumu_2d, s, ep, pose.time);
        }

        // 4. Digital Holographic Amumu Character (Head, Bandages, Sad Eyes, Tears, Poses, Runes)
        let (cast_hand_world, body_root) = self.build_digital_amumu(pose, amumu_2d, s, facing_sign);

        // 5. Q — Bandage Toss (Stretchy Glowing Dual-Edge Bandage Ribbon + Impact Wrap)
        if let Some(tip_px) = pose.q_bandage_tip_px {
            let tip_2d = px_to_world(tip_px);
            self.build_amumu_q_bandage(
                cast_hand_world,
                Vec3::new(tip_2d.x, tip_2d.y, 0.14),
                s,
                pose.time,
                pose.q_latched,
                pose.q_pulling,
            );
        }

        // 6. Floating Egyptian Cyan Runes & Starfield Stardust Aura (matches splash art + whale!)
        self.build_amumu_aura_and_runes(body_root, amumu_2d, s, pose.time, pose.sit_blend);

        // 7. Spawned Holographic Minion Creeps + Passive Curse Rune + Stun Stars + Bandage Wraps
        for creep in &pose.creeps {
            if !creep.active || creep.opacity <= 0.01 {
                continue;
            }
            let c_2d = px_to_world(creep.pos_px);
            let flinch_world = (creep.flinch_px / tile_h) * 2.0;
            let spin = if creep.stun_timer > 0.0 {
                (pose.time * 9.0).sin() * 0.14
            } else {
                0.0
            };
            self.build_digital_creep(
                c_2d,
                flinch_world,
                spin,
                creep.facing,
                creep.hp_frac,
                creep.opacity,
                s * 0.56,
                pose.time,
            );
            self.build_creep_amumu_debuffs(creep, c_2d, flinch_world, s * 0.56, pose.time);
        }
    }

    /// Build cute chibi digital holographic Amumu matching the splash art:
    /// oversized wrapped mummy head, iconic floating head-bandage loop, blazing
    /// warm golden-yellow sad eyes with glistening cyan tears, compact wrapped
    /// torso, dangling bandage tails, and expressive arms/legs (including SitSad
    /// chin-in-hand + palm runes!).
    fn build_digital_amumu(
        &mut self,
        pose: &AmumuPose,
        center: Vec2,
        s: f32,
        facing_sign: f32,
    ) -> (Vec3, Mat4) {
        let neon_emerald = [0.14, 0.96, 0.54];
        let neon_mint = [0.06, 0.94, 0.84];
        let neon_pale = [0.76, 1.00, 0.88];
        let tear_cyan = [0.08, 0.96, 1.00];
        let eye_gold = [1.00, 0.90, 0.28];
        let eye_warm = [1.00, 0.68, 0.14];

        let sit = pose.sit_blend;
        let anger = pose.anger_blend;
        let lunge = pose.attack_lunge;

        // Cute gentle sad sigh sway when sitting; lively hop/bounce when walking or casting!
        let sway = if sit > 0.5 {
            (pose.time * 1.8).sin() * 0.06
        } else if pose.action == AmumuAction::ComboE {
            (pose.time * 18.0).sin() * 0.16
        } else {
            (pose.walk_phase).sin() * 0.05
        };

        let drop_y = -0.14 * sit + pose.hop_offset;
        let lunge_x = facing_sign * lunge * 0.26;
        let yaw = if facing_sign > 0.0 { -0.58 } else { PI + 0.58 };

        let root = Mat4::from_translation(Vec3::new(center.x + lunge_x * s, center.y + drop_y * s, 0.0))
            * Mat4::from_rotation_z(sway - lunge * 0.24 * facing_sign)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // --- 1. OVERSIZED CUTE WRAPPED MUMMY HEAD ---
        let head_tilt = 0.14 * sit - 0.12 * anger + (pose.time * 1.6).sin() * 0.04 * sit;
        let head_m = root
            * Mat4::from_translation(Vec3::new(0.06, 0.34 - 0.04 * sit, 0.0))
            * Mat4::from_rotation_z(head_tilt);

        // Sheer Fresnel rounded-blocky mummy head shell (emerald-mint hologram edge!)
        self.push_holo_ellipsoid(head_m, Vec3::new(0.45, 0.44, 0.43), 16, 10, neon_emerald, 0.85, 2.8);

        // Overlapping diagonal & horizontal mummy bandage-wrap wireframe bands around head!
        for (idx, &(y_off, tilt_x, tilt_z, rx, rz, col)) in [
            (0.32_f32, 0.10_f32, -0.06_f32, 0.34_f32, 0.33_f32, neon_emerald),
            (0.20, -0.08, 0.10, 0.43, 0.41, neon_mint),
            (0.08, 0.06, -0.08, 0.46, 0.44, neon_pale),
            (-0.07, -0.07, 0.06, 0.45, 0.43, neon_emerald),
            (-0.20, 0.08, -0.05, 0.42, 0.40, neon_mint),
            (-0.32, -0.05, 0.04, 0.34, 0.33, neon_emerald),
        ]
        .iter()
        .enumerate()
        {
            let bm = head_m
                * Mat4::from_translation(Vec3::new(0.0, y_off, 0.0))
                * Mat4::from_rotation_x(tilt_x)
                * Mat4::from_rotation_z(tilt_z);
            let glow = if idx % 2 == 0 { 1.55 } else { 1.35 };
            self.push_wire_ring(bm, rx, rz, 22, col, glow, 0.94);
        }
        // Subtle vertical silhouette meridian ribs framing his cute head outline
        for &ang in &[-1.15_f32, -0.50, 0.50, 1.15, 2.35, -2.35] {
            let mut prev: Option<Vec3> = None;
            for step in 0..=8 {
                let phi = -0.45 * PI + (step as f32 / 8.0) * (0.90 * PI);
                let p = Vec3::new(
                    phi.cos() * ang.cos() * 0.45,
                    phi.sin() * 0.44,
                    phi.cos() * ang.sin() * 0.43,
                );
                if let Some(pv) = prev {
                    self.push_line_xform(head_m, pv, p, neon_emerald, 0.90, 0.62);
                }
                prev = Some(p);
            }
        }

        // ICONIC FLOATING ARCHED HEAD-BANDAGE LOOP on top of head (just like the splash art!)
        let flutter = (pose.time * 3.4).sin() * 0.05;
        let loop_pts = [
            Vec3::new(0.24, 0.34, 0.08),
            Vec3::new(0.30, 0.52 + flutter, 0.14),
            Vec3::new(0.10, 0.62 + flutter * 1.2, 0.08),
            Vec3::new(-0.18, 0.54 + flutter * 0.8, -0.04),
            Vec3::new(-0.32, 0.38, -0.06),
        ];
        for i in 0..loop_pts.len() - 1 {
            let a = loop_pts[i];
            let b = loop_pts[i + 1];
            let width = Vec3::new(0.0, 0.055, 0.055);
            self.push_holo_quad(head_m, a, b, b + width, a + width, neon_emerald, 0.48);
            self.push_line_xform(head_m, a, b, neon_pale, 1.75, 0.96);
            self.push_line_xform(head_m, a + width, b + width, neon_mint, 1.50, 0.92);
        }
        // Loose fluttering mummy bandage tail streaming behind Amumu's head!
        let mut tail_prev = Vec3::new(-0.34, 0.24, -0.06);
        for seg in 1..=6 {
            let u = seg as f32 / 6.0;
            let wave = (pose.time * 5.2 - u * 3.6).sin() * (0.08 + u * 0.10);
            let cur = Vec3::new(-0.34 - u * 0.56, 0.24 + wave - u * 0.14, -0.06 + wave * 0.5);
            let ribbon_w = Vec3::new(0.0, 0.065 * (1.0 - u * 0.3), 0.0);
            self.push_line_xform(head_m, tail_prev, cur, neon_emerald, 1.55, 0.92 * (1.0 - u * 0.25));
            self.push_line_xform(head_m, tail_prev + ribbon_w, cur + ribbon_w, neon_mint, 1.35, 0.84 * (1.0 - u * 0.25));
            tail_prev = cur;
        }

        // --- BIG EXPRESSIVE GOLDEN-YELLOW SAD EYES + GLISTENING CYAN TEARS ---
        let eye_boost = 2.0 + anger * 0.65;
        for &side in &[-1.0_f32, 1.0_f32] {
            let eye_pos = Vec3::new(0.41, -0.01, side * 0.165);
            // Big cute glowing warm golden-yellow eye oval
            self.push_vfx_ellipsoid(
                head_m * Mat4::from_translation(eye_pos),
                Vec3::new(0.068, 0.095 - anger * 0.02, 0.088),
                10,
                6,
                eye_gold,
                eye_boost,
                0.98,
            );
            // Soft warm amber halo around each eye
            self.push_vfx_ellipsoid(
                head_m * Mat4::from_translation(eye_pos + Vec3::new(0.02, 0.0, 0.0)),
                Vec3::new(0.085, 0.115, 0.105),
                8,
                5,
                eye_warm,
                1.35,
                0.34,
            );

            // Expressive bandage brow ridge: slanted UP in middle when sad, V-down when E Tantrum angry!
            let brow_in_y = 0.115 * (1.0 - anger) + 0.055 * anger;
            let brow_out_y = 0.055 * (1.0 - anger) + 0.125 * anger;
            let brow_in = Vec3::new(0.46, brow_in_y, side * 0.075);
            let brow_out = Vec3::new(0.40, brow_out_y, side * 0.265);
            self.push_line_xform(head_m, brow_in, brow_out, neon_pale, 1.85, 0.98);

            // Glistening shimmering cyan teardrop pool rim tucked under each sad eye!
            let tear_rim_a = Vec3::new(0.45, -0.10, side * 0.09);
            let tear_rim_m = Vec3::new(0.46, -0.125, side * 0.165);
            let tear_rim_b = Vec3::new(0.42, -0.095, side * 0.24);
            self.push_line_xform(head_m, tear_rim_a, tear_rim_m, tear_cyan, 2.0, 0.95);
            self.push_line_xform(head_m, tear_rim_m, tear_rim_b, tear_cyan, 2.0, 0.95);

            // Animated falling glowing cyan teardrops rolling down cheeks (faster when W Despair is on!)
            let tear_speed = if pose.w_despair_alpha > 0.2 { 2.8 } else { 1.15 };
            let drop_count = if pose.w_despair_alpha > 0.2 { 3 } else { 2 };
            for d in 0..drop_count {
                let phase = (pose.time * tear_speed + d as f32 * (1.0 / drop_count as f32) + if side > 0.0 { 0.45 } else { 0.0 }) % 1.0;
                let drop_local = Vec3::new(
                    0.46 + phase * 0.14 * pose.w_despair_alpha,
                    -0.12 - phase * (0.48 + 0.35 * pose.w_despair_alpha),
                    side * (0.165 + phase * 0.10),
                );
                let drop_world = (head_m * drop_local.extend(1.0)).truncate();
                let drop_fade = (1.0 - phase).powf(0.8);
                self.push_spark_2d(drop_world.truncate(), (0.022 + 0.012 * pose.w_despair_alpha) * s, tear_cyan, 2.2, 0.95 * drop_fade);
            }
        }

        // Cute sad downturned mummy mouth crease (turns open shout during E Tantrum / R!)
        let m_left = Vec3::new(0.43, -0.22, -0.09);
        let m_mid = Vec3::new(0.46, -0.19 - anger * 0.04, 0.0);
        let m_right = Vec3::new(0.43, -0.22, 0.09);
        self.push_line_xform(head_m, m_left, m_mid, neon_pale, 1.45, 0.90);
        self.push_line_xform(head_m, m_mid, m_right, neon_pale, 1.45, 0.90);

        // --- 2. SMALL CUTE WRAPPED MUMMY TORSO ---
        self.push_holo_cylinder(
            root,
            Vec3::new(0.0, -0.44, 0.0),
            Vec3::new(0.02, -0.06, 0.0),
            0.22,
            0.25,
            12,
            neon_emerald,
            0.76,
            2.9,
        );
        for &(ty, r, col) in &[
            (-0.10_f32, 0.25_f32, neon_mint),
            (-0.22, 0.24, neon_emerald),
            (-0.34, 0.23, neon_pale),
            (-0.44, 0.22, neon_mint),
        ] {
            self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.01, ty, 0.0)), r, r * 0.94, 16, col, 1.45, 0.92);
        }
        // Criss-cross torso bandage seams
        for k in 0..4 {
            let a = (k as f32 / 4.0) * TAU + 0.4;
            let p0 = Vec3::new(a.cos() * 0.22, -0.44, a.sin() * 0.21);
            let p1 = Vec3::new((a + 0.45).cos() * 0.25, -0.10, (a + 0.45).sin() * 0.24);
            self.push_line_xform(root, p0, p1, neon_emerald, 1.05, 0.78);
        }

        // --- 3. EXPRESSIVE CUTE WRAPPED ARMS ---
        let mut cast_hand_world = Vec3::new(center.x + facing_sign * 0.35 * s, center.y, 0.08);
        let mut right_palm_world = Vec3::ZERO;

        for &side in &[-1.0_f32, 1.0_f32] {
            let sh = Vec3::new(0.02, -0.12, side * 0.27);
            let (elbow, hand) = if sit > 0.55 {
                if side < 0.0 {
                    // Left hand propping up his sad chin (splash art pose!)
                    (
                        sh + Vec3::new(0.16, -0.06, side * 0.14),
                        Vec3::new(0.24, 0.08, side * 0.28),
                    )
                } else {
                    // Right hand held out gently with swirling cyan magic runes hovering above palm!
                    (
                        sh + Vec3::new(0.20, -0.16, side * 0.08),
                        sh + Vec3::new(0.46, -0.08, -side * 0.04),
                    )
                }
            } else if pose.q_bandage_tip_px.is_some() && side > 0.0 {
                // Extended casting arm firing Q Bandage Toss!
                (
                    sh + Vec3::new(0.24, 0.04, side * 0.06),
                    sh + Vec3::new(0.50, 0.08, 0.0),
                )
            } else if matches!(pose.action, AmumuAction::ComboR) {
                // Both arms flung wide unleashing Curse of the Sad Mummy!
                (
                    sh + Vec3::new(0.12, 0.14, side * 0.24),
                    sh + Vec3::new(0.20, 0.34, side * 0.42),
                )
            } else if matches!(pose.action, AmumuAction::ComboE) {
                // Adorable flailing angry tantrum arms!
                let flail = (pose.time * 22.0 + side * 2.0).sin() * 0.22;
                (
                    sh + Vec3::new(0.16, 0.06 + flail, side * 0.16),
                    sh + Vec3::new(0.32, 0.18 - flail, side * 0.26),
                )
            } else if matches!(pose.action, AmumuAction::ExcitedHop) {
                // Happy excited raised little arms!
                (
                    sh + Vec3::new(0.14, 0.16, side * 0.16),
                    sh + Vec3::new(0.22, 0.34, side * 0.24),
                )
            } else {
                // Cute mummy walk arm swing
                let sw = pose.walk_phase.sin() * 0.24 * side;
                (
                    sh + Vec3::new(0.10 + sw, -0.18, side * 0.08),
                    sh + Vec3::new(0.22 + sw * 1.4, -0.32 + sw.abs() * 0.12, side * 0.06),
                )
            };

            self.push_holo_cylinder(root, sh, elbow, 0.085, 0.075, 8, neon_emerald, 0.72, 2.8);
            self.push_wire_limb(root, sh, elbow, 0.085, 0.075, neon_emerald, neon_mint, 1.30);
            self.push_holo_cylinder(root, elbow, hand, 0.078, 0.082, 8, neon_emerald, 0.76, 2.8);
            self.push_wire_limb(root, elbow, hand, 0.078, 0.082, neon_mint, neon_pale, 1.40);
            self.push_wire_ring(root * Mat4::from_translation(hand), 0.085, 0.085, 10, neon_pale, 1.50, 0.92);

            if side > 0.0 {
                cast_hand_world = (root * hand.extend(1.0)).truncate();
                right_palm_world = cast_hand_world;
            }
        }

        // Splash-art homage: glowing swirling cyan magic rings floating right above Amumu's open palm while SitSad!
        if sit > 0.55 {
            let pm = Mat4::from_translation(right_palm_world + Vec3::new(0.0, 0.08 * s, 0.08))
                * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0))
                * Mat4::from_rotation_z(pose.time * 2.2);
            self.push_wire_circle_xy(pm, 0.28 * s, 20, tear_cyan, 2.0, 0.92 * sit);
            self.push_wire_circle_xy(pm, 0.17 * s, 16, neon_pale, 1.8, 0.85 * sit);
            self.push_spark_2d(
                (right_palm_world + Vec3::new(0.0, 0.14 * s, 0.0)).truncate(),
                0.030 * s,
                tear_cyan,
                2.2,
                0.95 * sit,
            );
        }

        // --- 4. CUTE STUBBY WRAPPED LEGS & FEET ---
        let stride = if pose.action == AmumuAction::Walk {
            pose.walk_phase.sin() * 0.26
        } else {
            0.0
        };
        for &(side, ph) in &[(-1.0_f32, stride), (1.0_f32, -stride)] {
            let hip = Vec3::new(0.0, -0.44, side * 0.13);
            let (knee, foot) = if sit > 0.55 {
                // Cute tucked sitting legs!
                (
                    hip + Vec3::new(0.24, -0.10, side * 0.08),
                    hip + Vec3::new(0.16, -0.28, -side * 0.02),
                )
            } else if pose.q_pulling {
                // Zipping through the air with legs trailing behind!
                (
                    hip + Vec3::new(-0.18, -0.18, side * 0.04),
                    hip + Vec3::new(-0.34, -0.32, side * 0.06),
                )
            } else {
                (
                    hip + Vec3::new(ph * 0.18, -0.18, 0.0),
                    hip + Vec3::new(ph * 0.24 + 0.04, -0.36, 0.0),
                )
            };

            self.push_holo_cylinder(root, hip, knee, 0.095, 0.085, 8, neon_emerald, 0.72, 2.8);
            self.push_wire_limb(root, hip, knee, 0.095, 0.085, neon_emerald, neon_mint, 1.25);
            self.push_holo_cylinder(root, knee, foot, 0.088, 0.105, 8, neon_emerald, 0.76, 2.8);
            self.push_wire_limb(root, knee, foot, 0.088, 0.105, neon_mint, neon_pale, 1.35);
            self.push_wire_ring(root * Mat4::from_translation(foot), 0.11, 0.10, 10, neon_emerald, 1.45, 0.92);
        }

        // --- 5. SUBTLE ORBITING Q-CHARGE PIPS (Shows Amumu's 2 Stored Q Charges!) ---
        for charge_i in 0..pose.q_charges {
            let ang = pose.time * 2.4 + (charge_i as f32) * PI;
            let pip_world = Vec2::new(
                center.x + ang.cos() * 0.72 * s,
                center.y + 0.56 * s + ang.sin() * 0.14 * s,
            );
            self.push_spark_2d(pip_world, 0.042 * s, neon_pale, 2.2, 0.95);
            let pm = Mat4::from_translation(Vec3::new(pip_world.x, pip_world.y, 0.18));
            self.push_wire_circle_xy(pm, 0.068 * s, 8, neon_emerald, 1.75, 0.88);
        }

        (cast_hand_world, root)
    }

    /// Q — Bandage Toss: stretchy glowing dual-edge emerald-white ribbon with wavy
    /// spiral wrappings + impact ring burst at the stunned creep!
    fn build_amumu_q_bandage(
        &mut self,
        start: Vec3,
        tip: Vec3,
        s: f32,
        time: f32,
        latched: bool,
        pulling: bool,
    ) {
        let delta = tip - start;
        let dist = delta.length();
        if dist < 0.02 {
            return;
        }
        let dir = delta / dist;
        let perp = Vec3::new(-dir.y, dir.x, 0.0).normalize_or_zero();
        let segs = ((dist / (0.09 * s)).ceil() as usize).clamp(8, 36);

        let neon_emerald = [0.14, 0.98, 0.58];
        let neon_pale = [0.84, 1.00, 0.92];
        let neon_gold = [1.00, 0.90, 0.36];

        let mut prev_a = start;
        let mut prev_b = start;
        for i in 1..=segs {
            let u = i as f32 / segs as f32;
            let wave_amp = if pulling { 0.025 } else { 0.075 * (1.0 - (u - 0.5).abs() * 1.4).max(0.15) };
            let wave = (u * TAU * 2.5 - time * 18.0).sin() * wave_amp * s;
            let half_w = (0.055 * (1.0 - u * 0.25)) * s;
            let mid = start.lerp(tip, u) + perp * wave;
            let cur_a = mid + perp * half_w;
            let cur_b = mid - perp * half_w;

            // Sheer glowing bandage ribbon strip + crisp dual neon edges
            self.push_holo_quad(Mat4::IDENTITY, prev_a, cur_a, cur_b, prev_b, neon_emerald, 0.52);
            self.push_line_xform(Mat4::IDENTITY, prev_a, cur_a, neon_pale, 2.0, 0.98);
            self.push_line_xform(Mat4::IDENTITY, prev_b, cur_b, neon_emerald, 1.9, 0.96);
            if i % 3 == 0 {
                // Cross-stitch bandage crease
                self.push_line_xform(Mat4::IDENTITY, cur_a, prev_b, neon_pale, 1.3, 0.78);
            }
            prev_a = cur_a;
            prev_b = cur_b;
        }

        // Traveling sparkle particles along the taut bandage
        for k in 0..6 {
            let u = ((time * 2.6 + k as f32 / 6.0) % 1.0).clamp(0.0, 1.0);
            let p = start.lerp(tip, u);
            self.push_spark_2d(p.truncate(), 0.022 * s, neon_pale, 2.1, 0.95);
        }

        // Bandage latch splash ring + golden stun flash at tip!
        let r = if latched { 0.34 * s } else { 0.16 * s };
        let tm = Mat4::from_translation(Vec3::new(tip.x, tip.y, 0.18));
        self.push_wire_circle_xy(tm, r, 18, neon_pale, 2.1, 0.96);
        if latched {
            self.push_wire_circle_xy(tm, r * 0.65, 16, neon_gold, 2.0, 0.92);
            for k in 0..8 {
                let a = (k as f32 / 8.0) * TAU + time * 4.0;
                let sp = tip.truncate() + Vec2::new(a.cos() * r * 1.2, a.sin() * r * 1.2);
                self.push_spark_2d(sp, 0.024 * s, if k % 2 == 0 { neon_gold } else { neon_emerald }, 2.2, 0.95);
            }
        }
    }

    /// W — Despair: continuous pulsing glowing cyan/blue pool of crying tears around
    /// Amumu's feet + rippling rings + falling glowing teardrop streaks!
    fn build_amumu_w_despair(&mut self, center: Vec2, s: f32, alpha: f32, time: f32) {
        let foot = Vec2::new(center.x, center.y - 0.66 * s);
        let pool_r = 1.48 * s;

        let pool_m = Mat4::from_translation(Vec3::new(foot.x, foot.y, -0.04))
            * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0));

        // Outer & inner glowing neon tear pool boundary rings
        self.push_wire_circle_xy(pool_m, pool_r, 40, [0.08, 0.96, 1.00], 1.85, 0.90 * alpha);
        self.push_wire_circle_xy(pool_m, pool_r * 0.92, 34, [0.24, 0.68, 1.00], 1.35, 0.68 * alpha);

        // 3 continuously expanding concentric crying tear ripples across the puddle!
        for i in 0..3 {
            let phase = (time * 0.85 + i as f32 / 3.0) % 1.0;
            let rr = (0.22 + phase * 1.22) * s;
            let r_fade = (1.0 - phase) * (phase * 6.0).min(1.0) * alpha;
            self.push_wire_circle_xy(pool_m, rr, 28, [0.40, 0.95, 1.00], 1.65, 0.78 * r_fade);
        }

        // Falling glowing teardrop rain streaks & splashing bubbles around Amumu
        for k in 0..16 {
            let a = (k as f32 / 16.0) * TAU + (k as f32 * 0.7);
            let frac = (time * 1.45 + k as f32 * 0.23) % 1.0;
            let rad = (0.45 + (k % 4) as f32 * 0.26) * s;
            let x = foot.x + a.cos() * rad;
            let y_ground = foot.y + a.sin() * rad * 0.42;
            let y_drop = y_ground + (1.0 - frac) * 0.78 * s;

            let col = if k % 2 == 0 { [0.10, 0.98, 1.00] } else { [0.68, 0.96, 1.00] };
            self.push_line_xform(
                Mat4::IDENTITY,
                Vec3::new(x, y_drop, 0.04),
                Vec3::new(x, y_drop + 0.09 * s, 0.04),
                col,
                1.85,
                0.82 * alpha * (1.0 - frac * 0.4),
            );
            // Tiny splash sparkle when teardrop hits the pool!
            if frac > 0.78 {
                let sf = (1.0 - frac) / 0.22;
                self.push_spark_2d(Vec2::new(x, y_ground), 0.022 * s * sf, [0.82, 0.99, 1.0], 2.1, 0.92 * alpha);
            }
        }
    }

    /// E — Tantrum: fiery emerald-cyan radial anger shockwave ring + jagged tantrum shards!
    fn build_amumu_e_tantrum(&mut self, center: Vec2, s: f32, p: f32, time: f32) {
        let foot = Vec2::new(center.x, center.y - 0.56 * s);
        let fade = (1.0 - p).powf(1.1) * (p * 7.0).min(1.0);
        let r = (0.48 + p * 1.68) * s;

        let rm = Mat4::from_translation(Vec3::new(foot.x, foot.y, 0.04))
            * Mat4::from_scale(Vec3::new(1.0, 0.44, 1.0));
        self.push_wire_circle_xy(rm, r, 36, [0.14, 1.00, 0.62], 2.2, 0.98 * fade);
        self.push_wire_circle_xy(rm, r * 0.80, 30, [1.00, 0.88, 0.28], 1.85, 0.86 * fade);

        // Jagged angry tantrum spikes bursting outward around Amumu!
        for k in 0..14 {
            let a = (k as f32 / 14.0) * TAU + time * 3.0;
            let p0 = Vec3::new(foot.x + a.cos() * r * 0.58, foot.y + a.sin() * r * 0.25, 0.08);
            let p1 = Vec3::new(foot.x + a.cos() * r * 1.18, foot.y + a.sin() * r * 0.52 + 0.34 * s * (1.0 - p * 0.4), 0.10);
            let col = if k % 3 == 0 { [1.00, 0.86, 0.28] } else { [0.12, 0.98, 0.68] };
            self.push_line_xform(Mat4::IDENTITY, p0, p1, col, 2.1, 0.96 * fade);
            self.push_spark_2d(p1.truncate(), 0.024 * s * fade, col, 2.2, 0.96 * fade);
        }
    }

    /// R — Curse of the Sad Mummy: massive glowing circular Egyptian-rune mandala
    /// + crisscrossing golden-emerald bandage ribbons entangling every hit creep!
    fn build_amumu_r_curse<F>(
        &mut self,
        center: Vec2,
        pose: &AmumuPose,
        px_to_world: &F,
        s: f32,
        p: f32,
    ) where
        F: Fn(Vec2) -> Vec2,
    {
        let foot = Vec2::new(center.x, center.y - 0.54 * s);
        let expand = (p * 5.2).min(1.0);
        let fade = if p > 0.72 {
            ((1.0 - p) / 0.28).clamp(0.0, 1.0)
        } else {
            (p * 8.0).min(1.0)
        };
        if fade <= 0.01 {
            return;
        }

        let max_r = 2.45 * s * (0.35 + 0.65 * expand);
        let neon_emerald = [0.12, 0.98, 0.64];
        let neon_gold = [1.00, 0.88, 0.30];
        let neon_cyan = [0.10, 0.96, 1.00];

        let ground_m = Mat4::from_translation(Vec3::new(foot.x, foot.y, 0.02))
            * Mat4::from_scale(Vec3::new(1.0, 0.44, 1.0));

        // Triple concentric glowing Egyptian mandala rings + sheer golden-emerald inner glyph band
        self.push_wire_circle_xy(ground_m, max_r, 48, neon_emerald, 2.3, 0.98 * fade);
        self.push_wire_circle_xy(ground_m, max_r * 0.94, 48, neon_cyan, 1.95, 0.92 * fade);
        self.push_wire_circle_xy(ground_m, max_r * 0.84, 44, neon_gold, 2.15, 0.95 * fade);
        self.push_wire_circle_xy(ground_m, max_r * 0.44, 28, neon_cyan, 1.95, 0.90 * fade);

        // Iconic Sad Mummy geometric glyph / 8-pointed Egyptian curse star inside the mandala!
        let rot = pose.time * 0.65;
        for k in 0..8 {
            let a0 = (k as f32 / 8.0) * TAU + rot;
            let a1 = ((k + 3) as f32 / 8.0) * TAU + rot;
            let p0 = Vec3::new(foot.x + a0.cos() * max_r * 0.86, foot.y + a0.sin() * max_r * 0.86 * 0.44, 0.04);
            let p1 = Vec3::new(foot.x + a1.cos() * max_r * 0.86, foot.y + a1.sin() * max_r * 0.86 * 0.44, 0.04);
            let col = if k % 2 == 0 { neon_emerald } else { neon_gold };
            self.push_line_xform(Mat4::IDENTITY, p0, p1, col, 1.75, 0.85 * fade);

            // Outer rune notches & stardust beacons around the perimeter
            let rim_in = Vec3::new(foot.x + a0.cos() * max_r * 0.88, foot.y + a0.sin() * max_r * 0.88 * 0.44, 0.05);
            let rim_out = Vec3::new(foot.x + a0.cos() * max_r * 1.06, foot.y + a0.sin() * max_r * 1.06 * 0.44, 0.05);
            self.push_line_xform(Mat4::IDENTITY, rim_in, rim_out, neon_gold, 2.0, 0.94 * fade);
            self.push_spark_2d(rim_out.truncate(), 0.026 * s * fade, neon_gold, 2.2, 0.96 * fade);
        }

        // Radiating glowing bandage tethers snapping from the mandala to EVERY entangled creep!
        for c in &pose.creeps {
            if !c.active || c.opacity <= 0.05 {
                continue;
            }
            let c2d = px_to_world(c.pos_px);
            let start = Vec3::new(foot.x, foot.y + 0.10 * s, 0.08);
            let end = Vec3::new(c2d.x, c2d.y, 0.12);
            let dir = (end - start).normalize_or_zero();
            let perp = Vec3::new(-dir.y, dir.x, 0.0) * (0.045 * s);
            self.push_line_xform(Mat4::IDENTITY, start + perp, end + perp, neon_emerald, 2.0, 0.92 * fade);
            self.push_line_xform(Mat4::IDENTITY, start - perp, end - perp, neon_gold, 1.85, 0.88 * fade);
        }
    }

    /// Render Amumu's debuffs on a creep:
    /// - **Passive (Cursed Touch)**: Spinning arcane violet-cyan curse rune emblem floating above creep.
    /// - **Stun (Q 1.0s / R 1.5s)**: Orbiting bright golden stun stars around creep's head.
    /// - **Bandage Entangle (Q / R)**: Glowing emerald-white criss-cross bandage wraps binding the creep!
    fn build_creep_amumu_debuffs(
        &mut self,
        creep: &AmumuCreep,
        pos: Vec2,
        flinch_world: f32,
        s: f32,
        time: f32,
    ) {
        let opacity = creep.opacity;
        let base_y = pos.y + flinch_world;

        // 1. Passive — Cursed Touch mark (spinning arcane violet-cyan diamond & eye rune above health bar)
        if creep.curse_timer > 0.01 {
            let cf = (creep.curse_timer.min(0.4) / 0.4) * opacity;
            let cy = base_y + 1.58 * s;
            let cm = Mat4::from_translation(Vec3::new(pos.x, cy, 0.24))
                * Mat4::from_rotation_z(time * 2.6);
            self.push_wire_circle_xy(cm, 0.24 * s, 4, [0.76, 0.34, 1.00], 2.1, 0.96 * cf);
            let cm2 = Mat4::from_translation(Vec3::new(pos.x, cy, 0.24))
                * Mat4::from_rotation_z(-time * 2.0 + PI * 0.25);
            self.push_wire_circle_xy(cm2, 0.17 * s, 4, [0.14, 0.98, 0.92], 2.0, 0.92 * cf);
            self.push_spark_2d(Vec2::new(pos.x, cy), 0.055 * s, [0.88, 0.72, 1.0], 2.3, 0.96 * cf);
        }

        // 2. Stun halo — 3 orbiting bright golden-yellow stun stars above creep's hood!
        if creep.stun_timer > 0.01 {
            let sf = (creep.stun_timer.min(0.25) / 0.25) * opacity;
            let halo_y = base_y + 0.96 * s;
            let hm = Mat4::from_translation(Vec3::new(pos.x, halo_y, 0.22))
                * Mat4::from_scale(Vec3::new(1.0, 0.38, 1.0));
            self.push_wire_circle_xy(hm, 0.46 * s, 20, [1.0, 0.90, 0.28], 1.75, 0.80 * sf);
            for k in 0..3 {
                let a = time * 6.0 + (k as f32 / 3.0) * TAU;
                let sp = Vec2::new(pos.x + a.cos() * 0.46 * s, halo_y + a.sin() * 0.18 * s);
                self.push_spark_2d(sp, 0.075 * s, [1.0, 0.94, 0.32], 2.4, 0.98 * sf);
            }
        }

        // 3. Bandage Entangle — glowing crisscrossing emerald-white mummy bandages wrapping creep!
        if creep.entangled_timer > 0.01 {
            let ef = (creep.entangled_timer.min(0.3) / 0.3) * opacity;
            for &(dy, tilt, r) in &[(-0.34_f32, 0.24_f32, 0.50_f32), (-0.06, -0.22, 0.42), (0.20, 0.18, 0.36)] {
                let bm = Mat4::from_translation(Vec3::new(pos.x, base_y + dy * s, 0.18))
                    * Mat4::from_rotation_z(tilt)
                    * Mat4::from_scale(Vec3::new(1.0, 0.38, 1.0));
                self.push_wire_circle_xy(bm, r * s, 16, [0.16, 1.00, 0.64], 2.0, 0.94 * ef);
            }
        }

        // 4. Hit flash true-damage sparkle when struck while Cursed!
        if creep.hit_flash > 0.1 && creep.curse_timer > 0.01 {
            self.push_spark_2d(
                Vec2::new(pos.x, base_y + 0.15 * s),
                0.18 * s * creep.hit_flash,
                [0.86, 0.62, 1.0],
                2.4,
                0.92 * creep.hit_flash,
            );
        }
    }

    /// Glowing starlight + tiny cyan teardrop footprints left behind as Amumu waddles/zips!
    fn build_amumu_footsteps<F>(&mut self, pose: &AmumuPose, px_to_world: &F, s: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        for fs in &pose.footsteps {
            if !fs.active {
                continue;
            }
            let age = fs.age.clamp(0.0, 1.0);
            let fade = (age * 8.0).min(1.0) * (1.0 - age).powf(1.45);
            if fade <= 0.01 {
                continue;
            }
            let center = px_to_world(fs.pos_px);
            let ripple_r = (0.12 + age * 0.42) * s;

            let rm = Mat4::from_translation(Vec3::new(center.x, center.y, -0.02))
                * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0));
            self.push_wire_circle_xy(rm, ripple_r, 20, [0.12, 0.98, 0.72], 1.65, 0.76 * fade);
            self.push_wire_circle_xy(rm, ripple_r * 0.58, 14, [0.08, 0.94, 1.00], 1.30, 0.54 * fade);

            let star_r = (0.085 * (1.0 - age * 0.45)) * s;
            let twinkle = 0.72 + 0.28 * (pose.time * 7.0 + fs.seed as f32).sin();
            self.push_line_xform(
                Mat4::IDENTITY,
                Vec3::new(center.x - star_r * 1.5, center.y, 0.05),
                Vec3::new(center.x + star_r * 1.5, center.y, 0.05),
                [0.84, 1.00, 0.92],
                2.1,
                0.92 * fade * twinkle,
            );
            self.push_line_xform(
                Mat4::IDENTITY,
                Vec3::new(center.x, center.y - star_r * 1.15, 0.05),
                Vec3::new(center.x, center.y + star_r * 1.15, 0.05),
                [0.10, 0.98, 0.86],
                2.1,
                0.92 * fade * twinkle,
            );
            self.push_spark_2d(center, star_r * 0.48, [0.92, 1.0, 0.96], 2.2, 0.95 * fade * twinkle);

            let mut rng = FastRng::new((fs.seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x414D_5553);
            for k in 0..12 {
                let ang = rng.range(0.0, TAU);
                let spd = rng.range(0.20, 0.65);
                let sp = center
                    + Vec2::new(
                        ang.cos() * spd * age * s,
                        ang.sin() * spd * 0.42 * age * s + age * rng.range(0.08, 0.30) * s,
                    );
                let col = if k % 3 == 0 {
                    [0.12, 0.98, 0.64] // emerald mint star
                } else if k % 3 == 1 {
                    [0.08, 0.96, 1.00] // tear cyan star
                } else {
                    [1.00, 0.92, 0.48] // soft golden sparkle
                };
                self.push_spark_2d(sp, rng.range(0.008, 0.018) * s * (1.1 - age * 0.5), col, 1.85, 0.90 * fade);
            }
        }
    }

    /// Floating glowing Egyptian mini-runes (Eye of Horus, Ankh, Crescent) + twinkling
    /// digital starfield particles drifting around Amumu (directly echoing the splash art!).
    fn build_amumu_aura_and_runes(&mut self, root: Mat4, center: Vec2, s: f32, time: f32, sit_blend: f32) {
        // 1. Floating cyan/blue Egyptian mini-runes drifting upward around Amumu
        let rune_count = if sit_blend > 0.5 { 6 } else { 4 };
        for i in 0..rune_count {
            let phase = (time * 0.38 + i as f32 / rune_count as f32) % 1.0;
            let ang = (i as f32 / rune_count as f32) * TAU + time * 0.45;
            let r_dist = (0.86 + (i % 2) as f32 * 0.28) * s;
            let pos = Vec2::new(
                center.x + ang.cos() * r_dist,
                center.y - 0.52 * s + phase * 1.45 * s,
            );
            let fade = (phase * 4.0).min(1.0) * ((1.0 - phase) * 3.0).min(1.0);
            let col = if i % 2 == 0 { [0.14, 0.96, 1.00] } else { [0.46, 0.78, 1.00] };
            let rs = 0.085 * s;
            let rm = Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.16));

            if i % 3 == 0 {
                // Mini Eye-of-Horus glyph (diamond eye + eyebrow + tear line)
                self.push_line_xform(rm, Vec3::new(-rs, 0.0, 0.0), Vec3::new(0.0, rs * 0.55, 0.0), col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(0.0, rs * 0.55, 0.0), Vec3::new(rs, 0.0, 0.0), col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(rs, 0.0, 0.0), Vec3::new(0.0, -rs * 0.55, 0.0), col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(0.0, -rs * 0.55, 0.0), Vec3::new(-rs, 0.0, 0.0), col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(0.0, -rs * 0.55, 0.0), Vec3::new(0.0, -rs * 1.25, 0.0), col, 1.8, 0.88 * fade);
            } else if i % 3 == 1 {
                // Mini Ankh glyph (top loop + cross)
                self.push_wire_circle_xy(rm * Mat4::from_translation(Vec3::new(0.0, rs * 0.55, 0.0)), rs * 0.42, 8, col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(0.0, rs * 0.12, 0.0), Vec3::new(0.0, -rs * 1.0, 0.0), col, 1.9, 0.92 * fade);
                self.push_line_xform(rm, Vec3::new(-rs * 0.62, -rs * 0.12, 0.0), Vec3::new(rs * 0.62, -rs * 0.12, 0.0), col, 1.9, 0.92 * fade);
            } else {
                // Mini Crescent + Star rune
                self.push_wire_circle_xy(rm, rs * 0.55, 10, col, 1.8, 0.88 * fade);
                self.push_spark_2d(pos + Vec2::new(0.0, rs * 0.75), 0.020 * s, [0.86, 0.99, 1.0], 2.1, 0.92 * fade);
            }
        }

        // 2. Twinkling digital starfield particles carpeting Amumu's holographic silhouette
        let mut rng = FastRng::new(0x414D_554D_555F_5354);
        for i in 0..190 {
            let ang = rng.range(0.0, TAU);
            let y = rng.range(-0.88, 0.92);
            let rad = if y > 0.0 {
                rng.range(0.30, 0.66)
            } else {
                rng.range(0.20, 0.54)
            };
            let drift = (time * rng.range(0.9, 2.3) + i as f32).sin() * 0.04;
            let local = Vec3::new(ang.cos() * rad + drift, y + drift * 0.5, ang.sin() * rad);
            let world = (root * local.extend(1.0)).truncate();
            let twinkle = 0.30 + 0.70 * (0.5 + 0.5 * (time * 3.6 + i as f32 * 1.9).sin());
            let col = if i % 9 == 0 {
                [1.00, 0.90, 0.32] // golden eye-glint star
            } else if i % 3 == 0 {
                [0.14, 0.98, 0.60] // emerald mint star
            } else if i % 2 == 0 {
                [0.10, 0.96, 1.00] // tear cyan star
            } else {
                [0.78, 1.00, 0.94] // crisp ice-mint star
            };
            self.push_spark_2d(world.truncate(), rng.range(0.008, 0.018) * s, col, 1.75, 0.88 * twinkle);
        }
    }
}
