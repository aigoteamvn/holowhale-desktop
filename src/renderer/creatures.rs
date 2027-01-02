//! Digital holographic renderers for the 3 bioluminescent Animal creatures:
//! - **Chuồn Chuồn (Dragonfly)**: Iridescent turquoise/sapphire/violet 4-wing
//!   crystal wireframe dragonfly with articulated segmented abdomen, sparkling
//!   compound eyes, shimmering iridescent dust trails, and water-skim ripples.
//! - **Đom Đóm (Firefly)**: Warm golden-chartreuse lantern firefly with glowing
//!   elytra wings, curved antennae, pulsing lantern tail aura, bioluminescent
//!   flash rings, and 3 companion dancing firefly wisps!
//! - **Dế Mèn (Cricket)**: Heroic emerald-jade & neon gold armored cricket with
//!   long sweeping glowing antennae, folded jumping hind legs, articulated thorax,
//!   parabolic jump starlight trail, and joyful wing-rub musical chirp waves + ♪ notes!

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use crate::animation::creatures::{CreatureAction, CreatureKind, CreaturePose};
use crate::animation::physics::FastRng;
use crate::renderer::nautilus::NautilusMeshBuilder;

impl NautilusMeshBuilder {
    /// Rebuild one of the 3 bioluminescent Animal creatures into the shared GPU buffers.
    pub fn build_creature(&mut self, pose: &CreaturePose) {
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

        let base_2d = px_to_world(pose.pos_px);
        let jump_w = (pose.jump_height_px / tile_h) * 2.0;
        let center = Vec2::new(base_2d.x, base_2d.y + jump_w);
        let s = 0.23 * pose.scale;
        let facing_sign = if pose.facing_yaw.cos() >= 0.0 { 1.0_f32 } else { -1.0_f32 };

        // 0. Glowing starlight / pollen / wing-shimmer trail
        self.build_creature_trails(pose, &px_to_world, s);

        match pose.kind {
            CreatureKind::Dragonfly => self.build_dragonfly(pose, center, &px_to_world, s, facing_sign),
            CreatureKind::Firefly => self.build_firefly(pose, center, &px_to_world, s, facing_sign),
            CreatureKind::Cricket => self.build_cricket(pose, center, base_2d, s, facing_sign),
        }
    }

    /// **Chuồn Chuồn (Dragonfly)** — Iridescent 4-wing holographic crystal dragonfly!
    fn build_dragonfly<F>(&mut self, pose: &CreaturePose, center: Vec2, px_to_world: &F, s: f32, facing_sign: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        let neon_cyan = [0.06, 0.96, 1.00];
        let neon_sapphire = [0.22, 0.58, 1.00];
        let neon_violet = [0.68, 0.42, 1.00];
        let neon_ice = [0.84, 0.99, 1.00];

        let yaw = if facing_sign > 0.0 { -0.45 } else { PI + 0.45 };
        let root = Mat4::from_translation(Vec3::new(center.x, center.y, 0.05))
            * Mat4::from_rotation_z(pose.pitch_rad * facing_sign)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // 1. Sculpted Head + Large Iridescent Compound Eyes
        let head = Vec3::new(0.46, 0.06, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(head), Vec3::new(0.16, 0.14, 0.19), 10, 6, neon_cyan, 0.88, 2.6);
        self.push_wire_ring(root * Mat4::from_translation(head), 0.16, 0.19, 12, neon_ice, 1.6, 0.95);
        for &side in &[-1.0_f32, 1.0_f32] {
            let eye = head + Vec3::new(0.06, 0.03, side * 0.12);
            self.push_vfx_ellipsoid(root * Mat4::from_translation(eye), Vec3::new(0.09, 0.10, 0.085), 8, 5, neon_cyan, 2.0, 0.95);
            self.push_wire_circle_xy(
                root * Mat4::from_translation(eye) * Mat4::from_rotation_y(PI * 0.5),
                0.095,
                10,
                neon_ice,
                1.7,
                0.92,
            );
        }

        // 2. Sculpted Glowing Thorax
        let thorax = Vec3::new(0.16, 0.03, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(thorax), Vec3::new(0.26, 0.18, 0.17), 12, 7, neon_sapphire, 0.85, 2.8);
        for &xoff in &[-0.10_f32, 0.02, 0.14] {
            self.push_wire_ring(
                root * Mat4::from_translation(thorax + Vec3::new(xoff, 0.0, 0.0)) * Mat4::from_rotation_z(PI * 0.5),
                0.17,
                0.16,
                14,
                neon_cyan,
                1.5,
                0.92,
            );
        }

        // 3. Long Graceful 8-Segment Articulated Dragonfly Abdomen (gentle tail curve!)
        let mut prev_seg = Vec3::new(-0.08, 0.0, 0.0);
        let mut prev_r = 0.105_f32;
        for seg in 1..=8 {
            let u = seg as f32 / 8.0;
            let wave = (pose.time * 4.5 - u * 2.5).sin() * 0.045 * u;
            let droop = -0.14 * u * u;
            let cur = Vec3::new(-0.08 - u * 1.48, droop + wave, 0.0);
            let r = 0.095 * (1.0 - u * 0.42) + if seg == 8 { 0.02 } else { 0.0 };
            let col = if seg % 2 == 0 { neon_cyan } else { neon_sapphire };
            self.push_holo_cylinder(root, prev_seg, cur, prev_r, r, 8, col, 0.80, 2.6);
            self.push_wire_limb(root, prev_seg, cur, prev_r, r, col, neon_ice, 1.45);
            self.push_wire_ring(
                root * Mat4::from_translation(cur) * Mat4::from_rotation_z(PI * 0.5),
                r * 1.15,
                r * 1.15,
                10,
                if seg % 2 == 0 { neon_ice } else { neon_violet },
                1.75,
                0.95,
            );
            prev_seg = cur;
            prev_r = r;
        }
        // Delicate forked tail pincers + glowing tail tip spark
        for &side in &[-1.0_f32, 1.0_f32] {
            self.push_line_xform(root, prev_seg, prev_seg + Vec3::new(-0.16, -0.02, side * 0.07), neon_ice, 1.8, 0.96);
        }
        let tail_w = (root * prev_seg.extend(1.0)).truncate();
        self.push_spark_2d(tail_w.truncate(), 0.032 * s, neon_cyan, 2.2, 0.95);

        // 4. Four Translucent Iridescent Crystalline Wireframe Wings soaring proudly above thorax!
        let flap = pose.wing_phase.sin();
        let hind_flap = (pose.wing_phase + 1.15).sin();
        for &(is_fore, x_attach, len, wid, sweep_x, flap_val) in &[
            (true, 0.24_f32, 1.48_f32, 0.26_f32, 0.22_f32, flap),
            (false, 0.06, 1.32, 0.29, -0.22, hind_flap),
        ] {
            let amp = if pose.action == CreatureAction::Rest { 0.14 } else { 0.34 };
            for &side in &[-1.0_f32, 1.0_f32] {
                // Positive dihedral angle tilts both left & right wings gracefully UPWARD in +Y!
                let dihedral = 0.52 + flap_val * amp;
                let wm = root
                    * Mat4::from_translation(Vec3::new(x_attach, 0.15, side * 0.10))
                    * Mat4::from_rotation_x(-side * dihedral);

                let mut prev_lead = Vec3::ZERO;
                let mut prev_trail = Vec3::ZERO;
                let segs = 7;
                for i in 1..=segs {
                    let t = i as f32 / segs as f32;
                    let z = side * len * t;
                    let env = (t * PI).sin().powf(0.65);
                    let lead_x = sweep_x * t + wid * 0.44 * env;
                    let trail_x = sweep_x * t - wid * 0.56 * env;
                    let cur_lead = Vec3::new(lead_x, 0.03 * env, z);
                    let cur_trail = Vec3::new(trail_x, -0.02 * env, z);

                    let strip_col = if is_fore {
                        [0.10 + t * 0.35, 0.94 - t * 0.25, 1.00]
                    } else {
                        [0.24 + t * 0.42, 0.72 - t * 0.18, 1.00]
                    };
                    self.push_holo_quad(wm, prev_lead, cur_lead, cur_trail, prev_trail, strip_col, 0.38);
                    self.push_line_xform(wm, prev_lead, cur_lead, neon_ice, 1.90, 0.98);
                    self.push_line_xform(wm, prev_trail, cur_trail, if is_fore { neon_cyan } else { neon_violet }, 1.65, 0.94);
                    if i < segs {
                        self.push_line_xform(wm, cur_lead, cur_trail, strip_col, 1.0, 0.70);
                        let mid_p = prev_lead.lerp(prev_trail, 0.5);
                        let mid_c = cur_lead.lerp(cur_trail, 0.5);
                        self.push_line_xform(wm, mid_p, mid_c, neon_cyan, 1.15, 0.78);
                    }
                    prev_lead = cur_lead;
                    prev_trail = cur_trail;
                }
                let tip_w = (wm * prev_lead.extend(1.0)).truncate();
                self.push_spark_2d(tip_w.truncate(), 0.022 * s, neon_ice, 2.0, 0.92);
            }
        }

        // 5. Water-Skim Expanding Neon Ripple Rings during SignatureShow!
        if let Some(sp) = pose.signature_progress {
            let r_pos = px_to_world(pose.ripple_origin_px);
            let rm = Mat4::from_translation(Vec3::new(r_pos.x, r_pos.y, -0.02))
                * Mat4::from_scale(Vec3::new(1.0, 0.40, 1.0));
            for ring in 0..3 {
                let lt = ((sp - ring as f32 * 0.18) / 0.65).clamp(0.0, 1.0);
                if lt <= 0.0 || lt >= 1.0 {
                    continue;
                }
                let fade = (1.0 - lt).powf(1.2) * (lt * 7.0).min(1.0);
                let rr = (0.35 + lt * 1.45 + ring as f32 * 0.25) * s;
                self.push_wire_circle_xy(rm, rr, 32, if ring == 0 { neon_ice } else { neon_cyan }, 2.0, 0.95 * fade);
            }
        }

        // 6. Iridescent Stardust Halo
        self.build_creature_sparks(root, s, pose.time, [neon_cyan, neon_violet, neon_ice], 130);
    }

    /// **Đom Đóm (Firefly)** — Warm glowing golden-chartreuse lantern firefly + 3 dancing companion wisps!
    fn build_firefly<F>(&mut self, pose: &CreaturePose, center: Vec2, px_to_world: &F, s: f32, facing_sign: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        let lantern_gold = [1.00, 0.92, 0.24];
        let lantern_lime = [0.68, 1.00, 0.24];
        let warm_amber = [1.00, 0.68, 0.14];
        let wing_cream = [0.95, 1.00, 0.72];
        let pulse = pose.glow_pulse;

        let yaw = if facing_sign > 0.0 { -0.52 } else { PI + 0.52 };
        let root = Mat4::from_translation(Vec3::new(center.x, center.y, 0.08))
            * Mat4::from_rotation_z(pose.pitch_rad * facing_sign)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // 1. Cute Rounded Head + Glowing Sweeping Curved Antennae
        let head = Vec3::new(0.42, 0.12, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(head), Vec3::new(0.16, 0.15, 0.16), 10, 6, warm_amber, 0.85, 2.7);
        self.push_wire_ring(root * Mat4::from_translation(head), 0.16, 0.16, 12, lantern_gold, 1.55, 0.94);
        for &side in &[-1.0_f32, 1.0_f32] {
            // Bright little eyes
            self.push_vfx_ellipsoid(root * Mat4::from_translation(head + Vec3::new(0.11, 0.03, side * 0.09)), Vec3::splat(0.045), 6, 4, wing_cream, 2.0, 0.96);
            // Graceful curved antennae
            let mut ap = head + Vec3::new(0.12, 0.10, side * 0.06);
            for k in 1..=5 {
                let u = k as f32 / 5.0;
                let w = (pose.time * 5.0 + side).sin() * 0.04 * u;
                let cur = head + Vec3::new(0.12 + u * 0.42, 0.10 + u * 0.34 - u * u * 0.14 + w, side * (0.06 + u * 0.24));
                self.push_line_xform(root, ap, cur, lantern_gold, 1.55, 0.92);
                ap = cur;
            }
            let tip = (root * ap.extend(1.0)).truncate();
            self.push_spark_2d(tip.truncate(), 0.018 * s, lantern_gold, 2.1, 0.95);
        }

        // 2. Thorax + Delicate Translucent Fluttering Wing-Covers (Elytra) & Inner Wings
        let thorax = Vec3::new(0.16, 0.08, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(thorax), Vec3::new(0.24, 0.18, 0.19), 12, 6, warm_amber, 0.80, 2.8);
        self.push_wire_ring(root * Mat4::from_translation(thorax), 0.24, 0.19, 14, lantern_gold, 1.45, 0.90);

        // Rapidly fluttering translucent upward-swept elytra & gossamer wings!
        let flap = pose.wing_phase.sin();
        for &side in &[-1.0_f32, 1.0_f32] {
            let wm = root
                * Mat4::from_translation(Vec3::new(0.14, 0.18, side * 0.10))
                * Mat4::from_rotation_x(-side * (0.62 + flap * 0.36));
            let mut pl = Vec3::ZERO;
            let mut pt = Vec3::ZERO;
            for i in 1..=6 {
                let t = i as f32 / 6.0;
                let env = (t * PI).sin().powf(0.7);
                let cl = Vec3::new(-0.14 * t + 0.18 * env, 0.04 * env, side * 0.98 * t);
                let ct = Vec3::new(-0.34 * t - 0.18 * env, -0.02 * env, side * 0.90 * t);
                self.push_holo_quad(wm, pl, cl, ct, pt, lantern_lime, 0.34);
                self.push_line_xform(wm, pl, cl, wing_cream, 1.80, 0.96);
                self.push_line_xform(wm, pt, ct, warm_amber, 1.55, 0.90);
                if i < 6 {
                    self.push_line_xform(wm, cl, ct, lantern_gold, 1.0, 0.65);
                }
                pl = cl;
                pt = ct;
            }
        }

        // 3. ICONIC CRISP WIREFRAME BIOLUMINESCENT LANTERN ABDOMEN (Transparent Fresnel + Warm Core!)
        let lantern_pos = Vec3::new(-0.28, -0.08, 0.0);
        let lantern_m = root * Mat4::from_translation(lantern_pos) * Mat4::from_rotation_z(-0.22);
        self.push_holo_ellipsoid(lantern_m, Vec3::new(0.40, 0.25, 0.25), 14, 8, lantern_lime, 0.85, 2.8);
        for &xo in &[-0.26_f32, -0.10, 0.06, 0.22] {
            let r = 0.25 * (1.0 - (xo / 0.42).powi(2)).max(0.25).sqrt();
            self.push_wire_ring(
                lantern_m * Mat4::from_translation(Vec3::new(xo, 0.0, 0.0)) * Mat4::from_rotation_z(PI * 0.5),
                r,
                r,
                16,
                lantern_gold,
                1.75 + pulse * 0.45,
                0.96,
            );
        }
        // Crisp compact warm golden-lime lantern heart (doesn't obscure the wireframe body!)
        let core_r = 0.13 + pulse * 0.03;
        self.push_vfx_ellipsoid(
            lantern_m * Mat4::from_translation(Vec3::new(-0.18, -0.02, 0.0)),
            Vec3::new(core_r * 1.25, core_r, core_r),
            10,
            6,
            lantern_gold,
            1.95 + pulse * 0.65,
            0.78,
        );
        // Delicate outer glowing wireframe aura ring around the lantern tip
        self.push_wire_ring(
            lantern_m * Mat4::from_translation(Vec3::new(-0.22, -0.02, 0.0)),
            0.34 + pulse * 0.06,
            0.34 + pulse * 0.06,
            18,
            lantern_lime,
            1.65,
            0.65 * pulse,
        );

        // 4. SignatureShow: Expanding Concentric Warm Bioluminescent Lantern Pulse Rings!
        if let Some(sp) = pose.signature_progress {
            let l_world = (lantern_m * Vec3::new(-0.12, -0.02, 0.0).extend(1.0)).truncate();
            let lm = Mat4::from_translation(Vec3::new(l_world.x, l_world.y, 0.14));
            for i in 0..3 {
                let lt = ((sp - i as f32 * 0.22) / 0.60).clamp(0.0, 1.0);
                if lt <= 0.0 || lt >= 1.0 {
                    continue;
                }
                let fade = (1.0 - lt).powf(1.2) * (lt * 6.0).min(1.0);
                let rr = (0.36 + lt * 1.48) * s;
                self.push_wire_circle_xy(lm, rr, 32, if i % 2 == 0 { lantern_gold } else { lantern_lime }, 2.1, 0.94 * fade);
            }
        }

        // 5. Three Adorable Companion Dancing Firefly Wisps orbiting the Hero Firefly!
        for wisp in &pose.companions {
            let wp = px_to_world(pose.pos_px + wisp.offset_px);
            let wr = (0.045 + 0.022 * wisp.pulse_phase) * s * wisp.size;
            self.push_spark_2d(wp, wr * 1.6, lantern_gold, 2.3, 0.96 * wisp.pulse_phase);
            let wm = Mat4::from_translation(Vec3::new(wp.x, wp.y, 0.16));
            self.push_wire_circle_xy(wm, wr * 2.4, 12, lantern_lime, 1.8, 0.72 * wisp.pulse_phase);
            // Tiny fluttering wings on each companion wisp
            let wf = (pose.time * 24.0 + wisp.size * 10.0).sin() * 0.04 * s;
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(wp.x, wp.y, 0.16), Vec3::new(wp.x - 0.09 * s, wp.y + 0.06 * s + wf, 0.16), wing_cream, 1.6, 0.85);
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(wp.x, wp.y, 0.16), Vec3::new(wp.x + 0.09 * s, wp.y + 0.06 * s - wf, 0.16), wing_cream, 1.6, 0.85);
        }

        // 6. Floating Golden Pollen Stardust
        self.build_creature_sparks(root, s, pose.time, [lantern_gold, lantern_lime, warm_amber], 140);
    }

    /// **Dế Mèn (Cricket)** — Spirited emerald-jade & neon gold armored cricket with high leaps & musical chirps!
    fn build_cricket(&mut self, pose: &CreaturePose, center: Vec2, ground_2d: Vec2, s: f32, facing_sign: f32) {
        let neon_emerald = [0.12, 0.96, 0.48];
        let neon_jade = [0.06, 0.94, 0.80];
        let neon_gold = [1.00, 0.88, 0.24];
        let neon_mint = [0.78, 1.00, 0.88];

        let crouch_drop = -0.14 * pose.crouch;
        let yaw = if facing_sign > 0.0 { -0.48 } else { PI + 0.48 };
        let root = Mat4::from_translation(Vec3::new(center.x, center.y + crouch_drop * s, 0.06))
            * Mat4::from_rotation_z(pose.pitch_rad * facing_sign)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // 1. Expressive Armored Cricket Head + Long Sweeping Flowing Antennae!
        let head = Vec3::new(0.46, 0.12, 0.0);
        self.push_holo_ellipsoid(root * Mat4::from_translation(head), Vec3::new(0.20, 0.20, 0.18), 10, 6, neon_emerald, 0.86, 2.7);
        self.push_wire_ring(root * Mat4::from_translation(head), 0.20, 0.18, 14, neon_gold, 1.6, 0.95);
        for &side in &[-1.0_f32, 1.0_f32] {
            // Bright spirited golden-mint eyes
            self.push_vfx_ellipsoid(root * Mat4::from_translation(head + Vec3::new(0.13, 0.05, side * 0.10)), Vec3::splat(0.052), 6, 4, neon_gold, 2.1, 0.96);
            // Iconic LONG sweeping curved Dế Mèn antennae!
            let mut ap = head + Vec3::new(0.14, 0.14, side * 0.06);
            for k in 1..=8 {
                let u = k as f32 / 8.0;
                let whip = (pose.time * 5.4 - u * 3.0 + side).sin() * 0.08 * u;
                let cur = head + Vec3::new(
                    0.14 + u * 0.62 - u * u * 0.95,
                    0.14 + u * 0.72 - u * u * 0.24 + whip,
                    side * (0.06 + u * 0.36),
                );
                self.push_line_xform(root, ap, cur, if k % 2 == 0 { neon_gold } else { neon_mint }, 1.65, 0.94 * (1.0 - u * 0.2));
                ap = cur;
            }
            let tip = (root * ap.extend(1.0)).truncate();
            self.push_spark_2d(tip.truncate(), 0.018 * s, neon_gold, 2.1, 0.94);
        }

        // 2. Sculpted Armored Thorax & Segmented Abdomen + Vibrating Forewings (Chirping!)
        self.push_holo_cylinder(root, Vec3::new(-0.56, -0.02, 0.0), Vec3::new(0.32, 0.10, 0.0), 0.15, 0.23, 12, neon_emerald, 0.84, 2.8);
        for &(xo, r, col) in &[
            (0.26_f32, 0.23_f32, neon_gold),
            (0.06, 0.22, neon_emerald),
            (-0.16, 0.20, neon_jade),
            (-0.36, 0.18, neon_emerald),
            (-0.54, 0.14, neon_gold),
        ] {
            self.push_wire_ring(
                root * Mat4::from_translation(Vec3::new(xo, 0.04 + xo * 0.10, 0.0)) * Mat4::from_rotation_z(PI * 0.5),
                r,
                r * 0.92,
                14,
                col,
                1.55,
                0.94,
            );
        }
        // Forewing plates along back (lift & vibrate rapidly during SignatureShow Chirp!)
        let chirp_lift = if pose.action == CreatureAction::SignatureShow {
            0.28 + pose.wing_phase.sin().abs() * 0.24
        } else {
            0.04
        };
        for &side in &[-1.0_f32, 1.0_f32] {
            let wm = root
                * Mat4::from_translation(Vec3::new(0.16, 0.22, side * 0.06))
                * Mat4::from_rotation_z(chirp_lift)
                * Mat4::from_rotation_x(side * (0.20 + chirp_lift * 0.6));
            self.push_wire_ellipse_xy(
                wm * Mat4::from_translation(Vec3::new(-0.34, 0.04, side * 0.06)),
                0.44,
                0.14,
                14,
                if pose.action == CreatureAction::SignatureShow { neon_gold } else { neon_mint },
                1.75,
                0.95,
            );
        }
        // Twin tail cerci
        for &side in &[-1.0_f32, 1.0_f32] {
            self.push_line_xform(root, Vec3::new(-0.56, -0.02, side * 0.05), Vec3::new(-0.88, 0.08, side * 0.18), neon_mint, 1.5, 0.90);
        }

        // 3. Iconic Power-Loaded Folded Hind Jumping Legs + Agile Front/Mid Legs!
        let in_air = pose.jump_height_px > 18.0;
        let leg_ext = if in_air { 0.85 } else { 0.0 };
        for &side in &[-1.0_f32, 1.0_f32] {
            let stride = if pose.action == CreatureAction::Roam {
                (pose.wing_phase + if side > 0.0 { 0.0 } else { PI }).sin() * 0.14
            } else {
                0.0
            };
            // Front & middle agile legs
            for &(bx, fx) in &[(0.24_f32, 0.42_f32), (0.04, 0.02)] {
                let hip = Vec3::new(bx, -0.08, side * 0.16);
                let knee = Vec3::new(bx + 0.08 + stride, -0.22 + crouch_drop * 0.4, side * 0.30);
                let foot = Vec3::new(fx + stride * 1.4, -0.44 + leg_ext * 0.14, side * 0.34);
                self.push_line_xform(root, hip, knee, neon_emerald, 1.5, 0.92);
                self.push_line_xform(root, knee, foot, neon_mint, 1.5, 0.92);
            }

            // Iconic oversized muscular Z-folded HIND JUMPING LEG!
            let h_hip = Vec3::new(-0.18, -0.04, side * 0.18);
            let h_knee = Vec3::new(
                -0.46 - leg_ext * 0.30,
                0.42 - pose.crouch * 0.14 - leg_ext * 0.38,
                side * 0.30,
            );
            let h_ankle = Vec3::new(
                -0.66 - leg_ext * 0.48,
                -0.40 - leg_ext * 0.24,
                side * 0.32,
            );
            let h_foot = h_ankle + Vec3::new(-0.16, -0.04, side * 0.06);
            self.push_holo_cylinder(root, h_hip, h_knee, 0.085, 0.055, 8, neon_emerald, 0.80, 2.6);
            self.push_wire_limb(root, h_hip, h_knee, 0.085, 0.055, neon_emerald, neon_gold, 1.55);
            self.push_wire_limb(root, h_knee, h_ankle, 0.042, 0.028, neon_jade, neon_mint, 1.50);
            self.push_line_xform(root, h_ankle, h_foot, neon_gold, 1.75, 0.95);
        }

        // Subtle shadow ring on ground during high parabolic leap
        if pose.jump_height_px > 12.0 {
            let gm = Mat4::from_translation(Vec3::new(ground_2d.x, ground_2d.y - 0.32 * s, -0.02))
                * Mat4::from_scale(Vec3::new(1.0, 0.36, 1.0));
            self.push_wire_circle_xy(gm, 0.52 * s, 20, neon_emerald, 1.4, 0.48);
        }

        // 4. SignatureShow: Joyful Musical Chirp Soundwave Rings + Floating Glowing ♪ ♫ Notes!
        if let Some(sp) = pose.signature_progress {
            let cm = Mat4::from_translation(Vec3::new(center.x, center.y + 0.16 * s, 0.12));
            for ring in 0..3 {
                let lt = ((sp * 1.4 - ring as f32 * 0.24) % 1.0).clamp(0.0, 1.0);
                let fade = (1.0 - lt).powf(1.1) * (lt * 7.0).min(1.0);
                let rr = (0.38 + lt * 1.45) * s;
                self.push_wire_circle_xy(cm, rr, 28, if ring % 2 == 0 { neon_gold } else { neon_jade }, 2.0, 0.90 * fade);
            }
            // Floating glowing wireframe musical eighth notes (♪) rising joyfully!
            for n in 0..4 {
                let phase = (pose.time * 0.95 + n as f32 * 0.25) % 1.0;
                let nx = center.x + (n as f32 - 1.5) * 0.42 * s + (phase * TAU).sin() * 0.14 * s;
                let ny = center.y + (0.35 + phase * 1.15) * s;
                let nf = (phase * 5.0).min(1.0) * ((1.0 - phase) * 3.0).min(1.0);
                let col = if n % 2 == 0 { neon_gold } else { neon_mint };
                let ns = 0.085 * s;
                let nm = Mat4::from_translation(Vec3::new(nx, ny, 0.18));
                self.push_wire_circle_xy(nm, ns * 0.55, 8, col, 2.0, 0.95 * nf);
                self.push_line_xform(nm, Vec3::new(ns * 0.52, 0.0, 0.0), Vec3::new(ns * 0.52, ns * 2.1, 0.0), col, 2.0, 0.95 * nf);
                self.push_line_xform(nm, Vec3::new(ns * 0.52, ns * 2.1, 0.0), Vec3::new(ns * 1.45, ns * 1.55, 0.0), col, 2.0, 0.95 * nf);
            }
        }

        // 5. Emerald & Gold Stardust Aura
        self.build_creature_sparks(root, s, pose.time, [neon_emerald, neon_gold, neon_mint], 125);
    }

    fn build_creature_trails<F>(&mut self, pose: &CreaturePose, px_to_world: &F, s: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        let (c_primary, c_secondary) = match pose.kind {
            CreatureKind::Dragonfly => ([0.08, 0.96, 1.00], [0.68, 0.44, 1.00]),
            CreatureKind::Firefly => ([1.00, 0.92, 0.26], [0.68, 1.00, 0.28]),
            CreatureKind::Cricket => ([0.14, 0.96, 0.52], [1.00, 0.88, 0.26]),
        };

        for tr in &pose.trails {
            if !tr.active {
                continue;
            }
            let age = tr.age.clamp(0.0, 1.0);
            let fade = (age * 8.0).min(1.0) * (1.0 - age).powf(1.4);
            if fade <= 0.01 {
                continue;
            }
            let c = px_to_world(tr.pos_px);
            let star_r = (0.075 * (1.0 - age * 0.45)) * s;
            let tw = 0.72 + 0.28 * (pose.time * 7.0 + tr.seed as f32).sin();

            if pose.kind == CreatureKind::Cricket {
                let rm = Mat4::from_translation(Vec3::new(c.x, c.y, -0.02)) * Mat4::from_scale(Vec3::new(1.0, 0.40, 1.0));
                self.push_wire_circle_xy(rm, (0.10 + age * 0.34) * s, 18, c_primary, 1.6, 0.70 * fade);
            }
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(c.x - star_r * 1.4, c.y, 0.04), Vec3::new(c.x + star_r * 1.4, c.y, 0.04), c_primary, 2.0, 0.90 * fade * tw);
            self.push_line_xform(Mat4::IDENTITY, Vec3::new(c.x, c.y - star_r * 1.1, 0.04), Vec3::new(c.x, c.y + star_r * 1.1, 0.04), c_secondary, 2.0, 0.90 * fade * tw);
            self.push_spark_2d(c, star_r * 0.55, [0.96, 1.0, 0.94], 2.2, 0.95 * fade * tw);

            let mut rng = FastRng::new((tr.seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x4352_4541);
            for k in 0..8 {
                let ang = rng.range(0.0, TAU);
                let spd = rng.range(0.16, 0.52);
                let sp = c + Vec2::new(ang.cos() * spd * age * s, ang.sin() * spd * 0.5 * age * s + age * 0.14 * s);
                self.push_spark_2d(sp, rng.range(0.008, 0.018) * s, if k % 2 == 0 { c_primary } else { c_secondary }, 1.85, 0.88 * fade);
            }
        }
    }

    fn build_creature_sparks(&mut self, root: Mat4, s: f32, time: f32, palette: [[f32; 3]; 3], count: usize) {
        let mut rng = FastRng::new(0x414E_494D_414C_5350);
        for i in 0..count {
            let ang = rng.range(0.0, TAU);
            let y = rng.range(-0.62, 0.72);
            let rad = rng.range(0.28, 1.12);
            let drift = (time * rng.range(0.9, 2.4) + i as f32).sin() * 0.05;
            let local = Vec3::new(ang.cos() * rad + drift, y + drift * 0.6, ang.sin() * rad);
            let world = (root * local.extend(1.0)).truncate();
            let tw = 0.30 + 0.70 * (0.5 + 0.5 * (time * 4.0 + i as f32 * 1.9).sin());
            self.push_spark_2d(world.truncate(), rng.range(0.008, 0.018) * s, palette[i % 3], 1.85, 0.88 * tw);
        }
    }
}
