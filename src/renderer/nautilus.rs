//! Digital holographic Nautilus (Titan of the Depths) — sheer Fresnel border
//! shell + razor-sharp neon wireframe silhouette matching the real Nautilus
//! splash art (domed 3-port diving helmet, overarching angular shoulder yoke,
//! twin blazing molten-orange visor eyes, glowing turquoise armor seams, broad
//! hunched pauldrons, colossal ornate barbed anchor + linked chain), plus
//! holographic minion creep and digital Q / W / E / R VFX + starfield sparks.

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};

use crate::animation::nautilus::{NautilusAction, NautilusPose};
use crate::animation::physics::FastRng;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct NautilusVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    /// `[emissive_mode (0=Fresnel shell, >0.5=crisp neon line/eye/spark), alpha, scanline, rim_power]`
    pub props: [f32; 4],
}

/// Reusable CPU geometry builder (zero heap reallocations per frame).
pub struct NautilusMeshBuilder {
    /// Sheer Fresnel holographic shell triangles (transparent center, neon edge).
    pub solid_verts: Vec<NautilusVertex>,
    pub solid_indices: Vec<u32>,
    /// Crisp 1px glowing neon wireframe borders, helmet ports, armor seams & anchor runes.
    pub line_verts: Vec<NautilusVertex>,
    /// Additive glowing eyes, digital pinpoint starfield particles, and Q/W/E/R VFX.
    pub vfx_verts: Vec<NautilusVertex>,
    pub vfx_indices: Vec<u32>,
}

impl Default for NautilusMeshBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl NautilusMeshBuilder {
    pub fn new() -> Self {
        Self {
            solid_verts: Vec::with_capacity(6000),
            solid_indices: Vec::with_capacity(18000),
            line_verts: Vec::with_capacity(8000),
            vfx_verts: Vec::with_capacity(6000),
            vfx_indices: Vec::with_capacity(16000),
        }
    }

    /// Rebuild digital holographic Nautilus, giant ornate anchor & chain,
    /// holographic minion creep, digital particles, and Q / W / E / R VFX.
    pub fn build(&mut self, pose: &NautilusPose) {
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

        let naut_2d = px_to_world(pose.pos_px);
        // Scale calibrated for 1408x960 tile (~100px body unit, >240px margin on all 4 sides)
        let s = 0.21 * pose.scale;
        let facing_sign = if pose.facing_yaw.cos() >= 0.0 { 1.0_f32 } else { -1.0_f32 };

        // 0. Glowing Whale-Style Starlight Footsteps & Expanding Ripple Trails!
        self.build_footstep_stars(pose, &px_to_world, s);

        // 1. Digital Holographic Nautilus Silhouette (Border Wireframe + Sheer Fresnel + Particles)
        let (hand_world, body_root) = self.build_digital_nautilus(pose, naut_2d, s, facing_sign);

        // 2. Colossal Ornate Digital Anchor + Linked Wireframe Chain
        if let Some(anchor_px) = pose.anchor_world_px {
            let anchor_2d = px_to_world(anchor_px);
            let dir = (anchor_2d - naut_2d).normalize_or_zero();
            let ang = dir.y.atan2(dir.x);
            self.build_digital_anchor(
                Vec3::new(anchor_2d.x, anchor_2d.y, 0.12),
                ang + PI * 0.5,
                s * 1.15,
                pose.time,
            );
            self.build_digital_chain(hand_world, Vec3::new(anchor_2d.x, anchor_2d.y, 0.10), s, pose.time);

            if pose.q_wall_hit {
                self.build_q_wall_impact(anchor_2d, pose.q_impact_flash, pose.time, s);
            }
            if pose.q_reeling {
                self.build_q_dash_wake(naut_2d, -dir, s, pose.time);
            }
        } else {
            let swing = pose.smooth_anchor_swing;
            let anchor_angle = if facing_sign > 0.0 { swing } else { PI - swing };
            self.build_digital_anchor(
                hand_world + Vec3::new(0.0, 0.0, 0.10),
                anchor_angle,
                s * 1.08,
                pose.time,
            );
        }

        // Sprinkle crisp digital starfield sparks along Nautilus's aura (matches whale's starfield!)
        self.build_digital_body_sparks(body_root, s, pose.time);

        // 3. W — Titan's Wrath (Holographic Wireframe Geodesic Sphere + Orbiting Neon Rings)
        if pose.w_shield_alpha > 0.01 {
            self.build_w_shield(naut_2d, s, pose.w_shield_alpha, pose.time);
        }

        // 4. E — Riptide (3 Expanding Concentric Neon Shockwave Rings + Wireframe Water Spikes)
        if let Some(ep) = pose.e_wave_progress {
            self.build_e_riptide(naut_2d, s, ep, pose.time);
        }

        // 5. R — Depth Charge (Holographic Crimson Minion Creep + Digital Geysers + Knockup)
        if pose.creep.active {
            let creep_2d = px_to_world(pose.creep.pos_px);
            let air_world = (pose.creep.air_height_px / tile_h) * 2.0;
            self.build_digital_creep(
                creep_2d,
                air_world,
                pose.creep.spin_rad,
                pose.creep.facing,
                pose.creep.hp_frac,
                pose.creep.opacity,
                s * 0.56,
                pose.time,
            );

            if let Some(rp) = pose.r_progress {
                let origin_2d = px_to_world(pose.r_origin_px);
                self.build_r_depth_charge(origin_2d, creep_2d, s, rp, pose.time);
            }
        }
    }

    fn build_digital_nautilus(
        &mut self,
        pose: &NautilusPose,
        center: Vec2,
        s: f32,
        facing_sign: f32,
    ) -> (Vec3, Mat4) {
        // Digital Holographic Nautilus Palette:
        // Crisp cobalt-blue & electric turquoise borders (matching the whale!) +
        // warm neon amber-bronze helmet/armor accents + blazing molten-orange visor eyes!
        let neon_cyan = [0.04, 0.96, 1.00];
        let neon_cobalt = [0.22, 0.62, 1.00];
        let neon_ice = [0.74, 0.96, 1.00];
        let holo_bronze = [0.90, 0.58, 0.28]; // subtle warm bronze hologram highlight on yoke/helmet
        let eye_orange = [1.00, 0.36, 0.04];
        let eye_core = [1.00, 0.84, 0.26];

        let bob = match pose.action {
            NautilusAction::Walk => (pose.walk_phase * 2.0).sin().abs() * 0.055 * s,
            NautilusAction::SkillW => 0.04 * s * (pose.time * 3.2).sin(),
            _ => 0.02 * s * (pose.time * 2.4).sin(),
        };
        let lean = pose.smooth_lean;

        // Strong 3/4 front-facing heroic stance so helmet 3-port center plate, yoke arch,
        // cheek-guards, and BOTH blazing molten eyes are unmistakable!
        let yaw = if facing_sign > 0.0 { -0.68 } else { PI + 0.68 };
        let root = Mat4::from_translation(Vec3::new(center.x, center.y + bob, 0.0))
            * Mat4::from_rotation_z(-lean)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(s));

        // --- 1. ICONIC DOMED DIVING HELMET + 3 VERTICAL PORTS + ARCHED YOKE + CHEEK GUARDS ---
        let helm_m = root * Mat4::from_translation(Vec3::new(0.14, 0.44, 0.0));

        // Ultra-sheer Fresnel dome shell (nearly invisible interior, crisp glowing edge border)
        self.push_holo_ellipsoid(helm_m, Vec3::new(0.36, 0.37, 0.35), 14, 8, neon_cobalt, 0.82, 3.0);

        // Helmet wireframe dome silhouette & curved vertical steel armor ribs (like splash art!)
        for &ang in &[-0.85_f32, -0.34, 0.34, 0.85, 1.55, -1.55] {
            let mut prev: Option<Vec3> = None;
            for step in 0..=10 {
                let phi = -0.35 + (step as f32 / 10.0) * (PI * 0.62);
                let p = Vec3::new(
                    phi.cos() * ang.cos() * 0.36,
                    phi.sin() * 0.37,
                    phi.cos() * ang.sin() * 0.35,
                );
                if let Some(pv) = prev {
                    let is_center = ang.abs() < 0.4;
                    let col = if is_center { holo_bronze } else { neon_cobalt };
                    self.push_line_xform(helm_m, pv, p, col, if is_center { 1.45 } else { 1.05 }, 0.92);
                }
                prev = Some(p);
            }
        }
        // Helmet brow rim & crown latitude rings
        self.push_wire_ring(helm_m * Mat4::from_translation(Vec3::new(0.0, -0.05, 0.0)), 0.36, 0.35, 18, neon_cyan, 1.35, 0.92);
        self.push_wire_ring(helm_m * Mat4::from_translation(Vec3::new(0.0, 0.24, 0.0)), 0.27, 0.26, 16, neon_cobalt, 0.95, 0.78);

        // Signature 3 VERTICAL CIRCULAR VISOR PORT HOLES down the center helmet strip!
        for (idx, &(py, px, r)) in [
            (0.22_f32, 0.27_f32, 0.042_f32),
            (0.11, 0.33, 0.046),
            (-0.01, 0.35, 0.046),
        ]
        .iter()
        .enumerate()
        {
            let tilt = -0.45 + idx as f32 * 0.18;
            let pm = helm_m
                * Mat4::from_translation(Vec3::new(px, py, 0.0))
                * Mat4::from_rotation_z(tilt)
                * Mat4::from_rotation_y(PI * 0.5);
            self.push_wire_circle_xy(pm, r, 10, neon_ice, 1.65, 0.96);
        }

        // Fierce Angular V-Notched Armored Cheek-Plates / Lower Jaw Guard framing the visor!
        for &side in &[-1.0_f32, 1.0_f32] {
            let p_chin = Vec3::new(0.42, -0.24, side * 0.10);
            let p_cheek_in = Vec3::new(0.39, -0.08, side * 0.09);
            let p_cheek_out = Vec3::new(0.26, -0.04, side * 0.32);
            let p_jaw_back = Vec3::new(0.14, -0.26, side * 0.36);
            self.push_line_xform(helm_m, p_chin, p_cheek_in, holo_bronze, 1.55, 0.95);
            self.push_line_xform(helm_m, p_cheek_in, p_cheek_out, neon_cyan, 1.50, 0.95);
            self.push_line_xform(helm_m, p_cheek_out, p_jaw_back, neon_cobalt, 1.35, 0.92);
            self.push_line_xform(helm_m, p_jaw_back, p_chin, neon_cyan, 1.45, 0.95);
            // Cross bevel line
            self.push_line_xform(helm_m, p_cheek_in, p_jaw_back, neon_cobalt, 0.85, 0.65);
        }

        // Iconic High Angular Overarching Shoulder Yoke / Collar Arch rising behind helmet!
        let yoke_pts = [
            Vec3::new(-0.08, -0.10, -0.54),
            Vec3::new(-0.18, 0.24, -0.48),
            Vec3::new(-0.22, 0.50, -0.32),
            Vec3::new(-0.22, 0.56, 0.0),
            Vec3::new(-0.22, 0.50, 0.32),
            Vec3::new(-0.18, 0.24, 0.48),
            Vec3::new(-0.08, -0.10, 0.54),
        ];
        // Double outer/inner wireframe arch forming the unmistakable Nautilus collar frame!
        for i in 0..yoke_pts.len() - 1 {
            let a = yoke_pts[i];
            let b = yoke_pts[i + 1];
            let a_in = a * 0.82 + Vec3::new(0.08, -0.02, 0.0);
            let b_in = b * 0.82 + Vec3::new(0.08, -0.02, 0.0);
            self.push_line_xform(helm_m, a, b, holo_bronze, 1.60, 0.96);
            self.push_line_xform(helm_m, a_in, b_in, neon_cyan, 1.35, 0.92);
            self.push_line_xform(helm_m, a, a_in, neon_cobalt, 1.10, 0.85);
        }

        // --- TWIN BLAZING MOLTEN-ORANGE VISOR EYES + LIGHT CONES (Hero Focal Point!) ---
        let eye_boost = if pose.w_shield_alpha > 0.1 || pose.action == NautilusAction::SkillR {
            2.4
        } else {
            1.95
        };
        for &side in &[-1.0_f32, 1.0_f32] {
            let eye_pos = Vec3::new(0.35, -0.05, side * 0.155);
            // Blazing orange-gold eye core
            self.push_vfx_ellipsoid(
                helm_m * Mat4::from_translation(eye_pos),
                Vec3::new(0.058, 0.044, 0.062),
                8,
                5,
                eye_core,
                eye_boost,
                0.98,
            );
            // Fiery volumetric amber-orange headlight beam flaring downward/forward from visor
            self.push_vfx_cone(
                helm_m,
                eye_pos,
                eye_pos + Vec3::new(0.24, -0.18, side * 0.06),
                0.038,
                0.135,
                8,
                eye_orange,
                eye_boost * 0.80,
                0.42,
            );
        }

        // --- 2. HUNCHED ARMORED TORSO, GLOWING TURQUOISE SEAMS & WAIST BELT ---
        self.push_holo_cylinder(root, Vec3::new(0.0, -0.44, 0.0), Vec3::new(0.05, 0.34, 0.0), 0.38, 0.56, 14, neon_cobalt, 0.72, 3.0);

        // Glowing turquoise abyssal energy seams (neck collar, chest seam, waist belt!)
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.06, 0.28, 0.0)), 0.54, 0.50, 20, neon_cyan, 1.85, 0.98);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.04, 0.02, 0.0)), 0.48, 0.45, 18, neon_cobalt, 1.15, 0.82);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.0, -0.24, 0.0)), 0.42, 0.40, 18, neon_cyan, 1.75, 0.96);
        self.push_wire_ring(root * Mat4::from_translation(Vec3::new(0.0, -0.42, 0.0)), 0.38, 0.36, 16, neon_cobalt, 1.05, 0.80);

        // Vertical segmented armor plate border ribs around torso
        for k in 0..8 {
            let a = (k as f32 / 8.0) * TAU;
            let p_bot = Vec3::new(a.cos() * 0.38, -0.42, a.sin() * 0.36);
            let p_mid = Vec3::new(0.04 + a.cos() * 0.48, 0.02, a.sin() * 0.45);
            let p_top = Vec3::new(0.06 + a.cos() * 0.54, 0.28, a.sin() * 0.50);
            self.push_line_xform(root, p_bot, p_mid, neon_cobalt, 1.05, 0.82);
            self.push_line_xform(root, p_mid, p_top, neon_cobalt, 1.15, 0.86);
        }

        // --- 3. MASSIVE CURVED PAULDRONS, ARMS & ARMORED GAUNTLETS ---
        let arm_raise = pose.smooth_arm_raise;

        let mut right_hand_world = Vec3::new(center.x + facing_sign * 0.48 * s, center.y, 0.05);

        for &side in &[-1.0_f32, 1.0_f32] {
            let sh = Vec3::new(0.04, 0.22, side * 0.60);
            // Sheer Fresnel shoulder pauldron shell
            self.push_holo_ellipsoid(root * Mat4::from_translation(sh), Vec3::new(0.32, 0.26, 0.30), 10, 6, neon_cobalt, 0.78, 2.9);
            // Crisp neon wireframe pauldron armor arcs & glowing turquoise under-seam!
            self.push_wire_ring(root * Mat4::from_translation(sh + Vec3::new(0.0, -0.10, side * 0.04)), 0.29, 0.27, 14, neon_cyan, 1.75, 0.96);
            self.push_wire_ring(root * Mat4::from_translation(sh + Vec3::new(0.0, 0.12, 0.0)), 0.25, 0.24, 12, holo_bronze, 1.25, 0.88);

            let local_lift = if side > 0.0 { arm_raise } else { -arm_raise * 0.45 };
            let elbow = sh + Vec3::new(0.20 + local_lift * 0.20, -0.28 + local_lift * 0.24, side * 0.10);
            let hand = elbow + Vec3::new(0.34 + local_lift * 0.16, -0.16 + local_lift * 0.30, -side * 0.06);

            self.push_holo_cylinder(root, sh, elbow, 0.16, 0.15, 8, neon_cobalt, 0.68, 2.9);
            self.push_wire_limb(root, sh, elbow, 0.16, 0.15, neon_cobalt, neon_cyan, 1.15);
            self.push_holo_cylinder(root, elbow, hand, 0.17, 0.21, 8, neon_cobalt, 0.75, 2.8);
            self.push_wire_limb(root, elbow, hand, 0.17, 0.21, holo_bronze, neon_cyan, 1.35);
            // Glowing cuff & clawed gauntlet outline
            self.push_wire_ring(root * Mat4::from_translation(hand), 0.19, 0.18, 10, neon_cyan, 1.50, 0.94);

            if side > 0.0 {
                right_hand_world = (root * hand.extend(1.0)).truncate();
            }
        }

        // --- 4. HEAVY DIVER LEGS, GLOWING KNEE SEAMS & ARMORED BOOTS ---
        let stride = if pose.action == NautilusAction::Walk {
            pose.walk_phase.sin() * 0.32
        } else {
            0.0
        };
        for &(side, phase_s) in &[(-1.0_f32, stride), (1.0_f32, -stride)] {
            let hip = Vec3::new(phase_s * 0.20, -0.42, side * 0.26);
            let knee = hip + Vec3::new(phase_s * 0.14, -0.34, 0.0);
            let foot = knee + Vec3::new(phase_s * 0.10, -0.38, 0.0);

            self.push_holo_cylinder(root, hip, knee, 0.18, 0.16, 8, neon_cobalt, 0.68, 2.9);
            self.push_wire_limb(root, hip, knee, 0.18, 0.16, neon_cobalt, neon_cyan, 1.10);
            self.push_wire_ring(root * Mat4::from_translation(knee), 0.175, 0.175, 12, neon_cyan, 1.65, 0.96);
            self.push_holo_cylinder(root, knee, foot, 0.17, 0.23, 8, neon_cobalt, 0.72, 2.8);
            self.push_wire_limb(root, knee, foot, 0.17, 0.23, neon_cobalt, holo_bronze, 1.25);
            self.push_wire_ring(root * Mat4::from_translation(foot), 0.24, 0.22, 12, neon_cyan, 1.35, 0.92);
        }

        (right_hand_world, root)
    }

    /// Build Nautilus's colossal ornate gothic barbed anchor in digital neon border style!
    fn build_digital_anchor(&mut self, origin: Vec3, angle_z: f32, s: f32, time: f32) {
        let m = Mat4::from_translation(origin)
            * Mat4::from_rotation_z(angle_z)
            * Mat4::from_scale(Vec3::splat(s));

        let neon_cyan = [0.06, 0.96, 1.00];
        let neon_cobalt = [0.22, 0.64, 1.00];
        let holo_bronze = [0.92, 0.56, 0.26];
        let neon_ice = [0.80, 0.98, 1.00];

        // Sheer Fresnel shaft + crisp beveled neon outline
        self.push_holo_cylinder(m, Vec3::new(0.0, -0.84, 0.0), Vec3::new(0.0, 0.94, 0.0), 0.13, 0.09, 8, neon_cobalt, 0.72, 2.8);
        self.push_wire_limb(m, Vec3::new(0.0, -0.84, 0.0), Vec3::new(0.0, 0.94, 0.0), 0.13, 0.09, neon_cyan, neon_cobalt, 1.35);

        // Ornate beveled upper collar casing with carved V-rune emblem (signature splash art!)
        let c0 = Vec3::new(-0.17, -0.05, 0.06);
        let c1 = Vec3::new(0.17, -0.05, 0.06);
        let c2 = Vec3::new(0.15, 0.58, 0.06);
        let c3 = Vec3::new(-0.15, 0.58, 0.06);
        self.push_line_xform(m, c0, c1, holo_bronze, 1.55, 0.96);
        self.push_line_xform(m, c1, c2, holo_bronze, 1.55, 0.96);
        self.push_line_xform(m, c2, c3, holo_bronze, 1.55, 0.96);
        self.push_line_xform(m, c3, c0, holo_bronze, 1.55, 0.96);
        // Carved diamond/V rune inside the collar plate
        self.push_line_xform(m, Vec3::new(-0.08, 0.44, 0.08), Vec3::new(0.0, 0.24, 0.08), neon_cyan, 1.70, 0.98);
        self.push_line_xform(m, Vec3::new(0.08, 0.44, 0.08), Vec3::new(0.0, 0.24, 0.08), neon_cyan, 1.70, 0.98);
        self.push_line_xform(m, Vec3::new(-0.08, 0.18, 0.08), Vec3::new(0.0, 0.02, 0.08), neon_cyan, 1.55, 0.95);
        self.push_line_xform(m, Vec3::new(0.08, 0.18, 0.08), Vec3::new(0.0, 0.02, 0.08), neon_cyan, 1.55, 0.95);

        // Heavy horizontal crossbar stock + top shackle ring
        self.push_wire_limb(m, Vec3::new(-0.42, 0.64, 0.0), Vec3::new(0.42, 0.64, 0.0), 0.075, 0.075, holo_bronze, neon_cyan, 1.45);
        self.push_wire_circle_xy(m * Mat4::from_translation(Vec3::new(0.0, 1.00, 0.0)), 0.14, 14, neon_cyan, 1.60, 0.96);
        self.push_wire_circle_xy(m * Mat4::from_translation(Vec3::new(0.0, 1.00, 0.0)), 0.10, 14, neon_cobalt, 1.15, 0.85);

        // Colossal sweeping gothic barbed battle-flukes (double-edged curved blade contours!)
        for &side in &[-1.0_f32, 1.0_f32] {
            let mut prev_out = Vec3::new(0.0, -0.88, 0.0);
            let mut prev_in = Vec3::new(0.0, -0.68, 0.0);
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let x_out = side * (0.14 + 0.64 * t.powf(0.84));
                let y_out = -0.90 + 0.72 * t * t;
                // Scalloped inner gothic curve matching the splash art anchor blade!
                let scallop = 0.045 * (t * PI * 2.0).sin().abs();
                let x_in = side * (0.12 + 0.52 * t.powf(0.88));
                let y_in = -0.68 + 0.64 * t * t + scallop;

                let cur_out = Vec3::new(x_out, y_out, 0.0);
                let cur_in = Vec3::new(x_in, y_in, 0.0);

                // Sheer translucent blade strip between outer & inner edges
                self.push_holo_quad(m, prev_out, cur_out, cur_in, prev_in, neon_cobalt, 0.42);
                // Razor-sharp glowing neon outer & inner contours
                self.push_line_xform(m, prev_out, cur_out, neon_cyan, 1.75, 0.98);
                self.push_line_xform(m, prev_in, cur_in, neon_ice, 1.45, 0.92);
                if i % 2 == 0 {
                    self.push_line_xform(m, cur_out, cur_in, neon_cobalt, 0.85, 0.68);
                }
                prev_out = cur_out;
                prev_in = cur_in;
            }
            // Sharp barbed spade blade point at each fluke tip
            let tip = prev_out + Vec3::new(-side * 0.14, 0.30, 0.0);
            let barb = prev_out + Vec3::new(side * 0.10, -0.06, 0.0);
            self.push_line_xform(m, prev_out, tip, neon_ice, 1.90, 0.98);
            self.push_line_xform(m, prev_in, tip, neon_cyan, 1.75, 0.98);
            self.push_line_xform(m, barb, tip, holo_bronze, 1.55, 0.95);
            self.push_line_xform(m, barb, prev_out, neon_cyan, 1.45, 0.92);

            // Twinkling sparks along anchor blade edge
            let sp_pos = (m * tip.extend(1.0)).truncate();
            let pulse = 0.6 + 0.4 * (time * 6.0 + side).sin();
            self.push_spark_2d(sp_pos.truncate(), 0.022 * s * pulse, neon_ice, 2.0, 0.95);
        }
    }

    /// Digital wireframe linked chain + glowing cyan energy tether + sparks!
    fn build_digital_chain(&mut self, a: Vec3, b: Vec3, s: f32, time: f32) {
        let delta = b - a;
        let dist = delta.length();
        if dist < 0.02 {
            return;
        }
        let dir = delta / dist;
        let links = ((dist / (0.14 * s)).ceil() as usize).clamp(4, 38);
        let ang = dir.y.atan2(dir.x);
        let neon_cyan = [0.08, 0.96, 1.00];
        let neon_cobalt = [0.24, 0.64, 1.00];
        let holo_bronze = [0.92, 0.60, 0.28];

        for i in 0..links {
            let t = (i as f32 + 0.5) / links as f32;
            let pos = a.lerp(b, t);
            let twist = if i % 2 == 0 { 0.0 } else { PI * 0.5 };
            let lm = Mat4::from_translation(pos)
                * Mat4::from_rotation_z(ang)
                * Mat4::from_rotation_x(twist);
            let col = if i % 3 == 0 { holo_bronze } else { neon_cyan };
            self.push_wire_ellipse_xy(lm, s * 0.11, s * 0.055, 10, col, 1.45, 0.94);
        }
        // Central glowing digital energy filament + traveling pulse sparks along chain
        self.push_line_xform(Mat4::IDENTITY, a, b, neon_cobalt, 1.35, 0.78);
        for k in 0..6 {
            let u = ((time * 2.2 + k as f32 / 6.0) % 1.0).clamp(0.0, 1.0);
            let p = a.lerp(b, u);
            self.push_spark_2d(p.truncate(), 0.020 * s, [0.85, 0.99, 1.0], 2.0, 0.92);
        }
    }

    /// Render glowing whale-style starlight footprints (twinkling 4-point cyan/ice star,
    /// delicate expanding sea-ripple ellipse, and dispersing stardust cloud) at each walk step!
    fn build_footstep_stars<F>(&mut self, pose: &NautilusPose, px_to_world: &F, s: f32)
    where
        F: Fn(Vec2) -> Vec2,
    {
        for fs in &pose.footsteps {
            if !fs.active {
                continue;
            }
            let age = fs.age.clamp(0.0, 1.0);
            let fade_in = (age * 8.0).min(1.0);
            let fade_out = (1.0 - age).powf(1.45);
            let fade = fade_in * fade_out;
            if fade <= 0.01 {
                continue;
            }

            let center = px_to_world(fs.pos_px);
            let ripple_r = (0.14 + age * 0.48) * s;

            // Delicate expanding holographic cyan water-ripple ring at the boot step
            let rm = Mat4::from_translation(Vec3::new(center.x, center.y, -0.02))
                * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0));
            self.push_wire_circle_xy(rm, ripple_r, 22, [0.06, 0.96, 1.0], 1.65, 0.72 * fade);
            self.push_wire_circle_xy(rm, ripple_r * 0.62, 16, [0.24, 0.66, 1.0], 1.25, 0.48 * fade);

            // Crisp bright 4-point star flare right where the boot touched down!
            let star_r = (0.095 * (1.0 - age * 0.45)) * s;
            let twinkle = 0.72 + 0.28 * (pose.time * 7.0 + fs.seed as f32).sin();
            self.push_line_xform(
                Mat4::IDENTITY,
                Vec3::new(center.x - star_r * 1.6, center.y, 0.05),
                Vec3::new(center.x + star_r * 1.6, center.y, 0.05),
                [0.84, 0.99, 1.0],
                2.1,
                0.92 * fade * twinkle,
            );
            self.push_line_xform(
                Mat4::IDENTITY,
                Vec3::new(center.x, center.y - star_r * 1.2, 0.05),
                Vec3::new(center.x, center.y + star_r * 1.2, 0.05),
                [0.08, 0.98, 1.0],
                2.1,
                0.92 * fade * twinkle,
            );
            self.push_spark_2d(center, star_r * 0.52, [0.92, 0.99, 1.0], 2.2, 0.95 * fade * twinkle);

            // Dispersing cloud of 14 crisp whale-style stardust particles drifting upward & outward!
            let mut rng = FastRng::new((fs.seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5741_4C4B);
            for k in 0..14 {
                let ang = rng.range(0.0, TAU);
                let spd = rng.range(0.22, 0.72);
                let drift_x = ang.cos() * spd * age * s;
                let drift_y = ang.sin() * spd * 0.42 * age * s + age * rng.range(0.08, 0.34) * s;
                let sp = center + Vec2::new(drift_x, drift_y);
                let p_twinkle = 0.45 + 0.55 * (0.5 + 0.5 * (pose.time * 6.0 + k as f32 * 2.1 + fs.seed as f32).sin());
                let col = if k % 3 == 0 {
                    [0.06, 0.96, 1.0] // bright turquoise-cyan
                } else if k % 3 == 1 {
                    [0.80, 0.95, 1.0] // crisp ice-white star
                } else {
                    [0.30, 0.66, 1.0] // periwinkle cobalt star
                };
                self.push_spark_2d(sp, rng.range(0.008, 0.020) * s * (1.1 - age * 0.5), col, 1.85, 0.92 * fade * p_twinkle);
            }
        }
    }

    /// Crisp starfield digital particles orbiting & carpeting Nautilus's borders (matches whale!).
    fn build_digital_body_sparks(&mut self, root: Mat4, s: f32, time: f32) {
        let mut rng = FastRng::new(0x4E41_5554_5350_4152);
        for i in 0..240 {
            let ang = rng.range(0.0, TAU);
            let y = rng.range(-1.14, 0.98);
            let rad = if y > 0.35 {
                rng.range(0.26, 0.54)
            } else if y > -0.30 {
                rng.range(0.36, 0.80)
            } else {
                rng.range(0.18, 0.54)
            };
            let drift = (time * rng.range(0.8, 2.2) + i as f32).sin() * 0.045;
            let local = Vec3::new(ang.cos() * rad + drift, y + drift * 0.5, ang.sin() * rad);
            let world = (root * local.extend(1.0)).truncate();
            let twinkle = 0.30 + 0.70 * (0.5 + 0.5 * (time * 3.8 + i as f32 * 1.7).sin());
            let col = if i % 11 == 0 {
                [1.0, 0.62, 0.18]
            } else if i % 3 == 0 {
                [0.06, 0.96, 1.0]
            } else if i % 2 == 0 {
                [0.82, 0.95, 1.0]
            } else {
                [0.32, 0.68, 1.0]
            };
            self.push_spark_2d(world.truncate(), rng.range(0.008, 0.019) * s, col, 1.75, 0.88 * twinkle);
        }
    }

    /// Q Wall Impact neon shockwave rings + radial electric sparks!
    fn build_q_wall_impact(&mut self, pos: Vec2, flash: f32, time: f32, s: f32) {
        let r = (0.35 + (1.0 - flash) * 0.72) * s;
        let m = Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.18));
        self.push_wire_circle_xy(m, r, 24, [0.08, 0.98, 1.0], 2.1, 0.96);
        self.push_wire_circle_xy(m, r * 0.65, 20, [1.0, 0.64, 0.18], 2.0, 0.90);
        for i in 0..12 {
            let a = (i as f32 / 12.0) * TAU + time * 1.8;
            let p0 = Vec3::new(pos.x + a.cos() * r * 0.35, pos.y + a.sin() * r * 0.35, 0.20);
            let p1 = Vec3::new(pos.x + a.cos() * r * 1.45, pos.y + a.sin() * r * 1.45, 0.20);
            let col = if i % 2 == 0 { [1.0, 0.65, 0.18] } else { [0.10, 0.98, 1.0] };
            self.push_line_xform(Mat4::IDENTITY, p0, p1, col, 2.0, 0.92);
            self.push_spark_2d(p1.truncate(), 0.024 * s, col, 2.2, 0.95);
        }
    }

    /// Dissolving neon digital particle wake while Nautilus reels along Q!
    fn build_q_dash_wake(&mut self, pos: Vec2, back_dir: Vec2, s: f32, time: f32) {
        let perp = Vec2::new(-back_dir.y, back_dir.x);
        for i in -3..=3 {
            let off = perp * (i as f32 * 0.20 * s);
            let len = (0.65 + 0.35 * (time * 12.0 + i as f32).sin().abs()) * s;
            let p0 = Vec3::new(pos.x + off.x, pos.y + off.y, 0.0);
            let p1 = Vec3::new(pos.x + off.x + back_dir.x * len, pos.y + off.y + back_dir.y * len, 0.0);
            self.push_line_xform(Mat4::IDENTITY, p0, p1, [0.08, 0.96, 1.0], 1.75, 0.85);
            for k in 1..=4 {
                let u = k as f32 / 4.0;
                let sp = p0.truncate().lerp(p1.truncate(), u);
                self.push_spark_2d(sp, 0.018 * s * (1.1 - u * 0.6), [0.75, 0.98, 1.0], 1.9, 0.85);
            }
        }
    }

    /// W — Titan's Wrath: sheer Fresnel holographic geodesic dome + razor-sharp wireframe orbital rings!
    fn build_w_shield(&mut self, center: Vec2, s: f32, alpha: f32, time: f32) {
        let m = Mat4::from_translation(Vec3::new(center.x, center.y, 0.05));
        // Ultra-sheer Fresnel glass shield rim (transparent center so Nautilus stays crystal clear!)
        self.push_holo_ellipsoid(m, Vec3::splat(1.24 * s), 18, 10, [0.04, 0.94, 0.86], 0.55 * alpha, 3.4);

        // 4 crisp rotating digital wireframe orbital rings
        for (i, &(tx, tz, spd, col)) in [
            (0.42_f32, 0.32_f32, 2.2_f32, [0.06, 0.98, 0.94]),
            (-0.55, -0.38, -2.9, [0.22, 0.72, 1.00]),
            (0.18, 0.92, 1.8, [0.04, 0.96, 0.78]),
            (-0.20, -0.88, -1.6, [0.76, 0.98, 1.00]),
        ]
        .iter()
        .enumerate()
        {
            let rm = m
                * Mat4::from_rotation_x(tx)
                * Mat4::from_rotation_z(tz)
                * Mat4::from_rotation_y(time * spd + i as f32);
            self.push_wire_ring(rm, (1.18 + i as f32 * 0.05) * s, (1.18 + i as f32 * 0.05) * s, 32, col, 1.85, 0.92 * alpha);
        }
        // Swirling shield sparks
        for k in 0..24 {
            let a = (k as f32 / 24.0) * TAU + time * 2.4;
            let p = center + Vec2::new(a.cos() * 1.24 * s, a.sin() * 1.24 * s);
            self.push_spark_2d(p, 0.018 * s, [0.16, 0.98, 0.96], 2.0, 0.90 * alpha);
        }
    }

    /// E — Riptide: 3 staggered concentric neon shockwave rings + jagged wireframe geyser spikes + sparks!
    fn build_e_riptide(&mut self, center: Vec2, s: f32, progress: f32, time: f32) {
        let foot = Vec2::new(center.x, center.y - 0.65 * s);
        for ring_idx in 0..3 {
            let start = ring_idx as f32 * 0.22;
            let local_t = ((progress - start) / 0.56).clamp(0.0, 1.0);
            if local_t <= 0.0 || local_t >= 1.0 {
                continue;
            }
            let fade = (1.0 - local_t).powf(1.15) * (local_t * 6.0).min(1.0);
            let radius = (0.72 + ring_idx as f32 * 0.72 + local_t * 0.58) * s;

            let rm = Mat4::from_translation(Vec3::new(foot.x, foot.y, 0.0))
                * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0));
            self.push_wire_circle_xy(rm, radius, 36, [0.06, 0.96, 1.0], 2.0, 0.96 * fade);
            self.push_wire_circle_xy(rm, radius * 0.92, 32, [0.22, 0.66, 1.0], 1.4, 0.75 * fade);

            let spikes = 12 + ring_idx * 4;
            for k in 0..spikes {
                let ang = (k as f32 / spikes as f32) * TAU + ring_idx as f32 * 0.35;
                let bx = foot.x + ang.cos() * radius;
                let by = foot.y + ang.sin() * radius * 0.42;
                let spike_h = (0.70 + 0.38 * ((k * 3) as f32).sin().abs()) * s * (4.0 * local_t * (1.0 - local_t));
                let half_w = 0.08 * s * fade;
                let col = if k % 2 == 0 { [0.08, 0.96, 1.0] } else { [0.76, 0.98, 1.0] };
                let apex = Vec3::new(bx + ang.cos() * 0.14 * s, by + spike_h, 0.08);
                let l_base = Vec3::new(bx - half_w, by, 0.02);
                let r_base = Vec3::new(bx + half_w, by, 0.02);

                // Crisp digital wireframe water-geyser shard + glowing spray tip spark
                self.push_line_xform(Mat4::IDENTITY, l_base, apex, col, 1.85, 0.94 * fade);
                self.push_line_xform(Mat4::IDENTITY, r_base, apex, col, 1.85, 0.94 * fade);
                self.push_line_xform(Mat4::IDENTITY, Vec3::new(bx, by, 0.02), apex, [0.85, 0.99, 1.0], 1.35, 0.80 * fade);
                let spark_y = by + spike_h + 0.08 * s * ((time * 8.0 + k as f32).sin().abs());
                self.push_spark_2d(Vec2::new(apex.x, spark_y), 0.018 * s * fade, col, 2.0, 0.92 * fade);
            }
        }
    }

    /// R — Depth Charge: spinning digital target reticle + 7 wireframe/spark depth-charge geysers + knockup blast!
    fn build_r_depth_charge(&mut self, origin: Vec2, creep: Vec2, s: f32, p: f32, time: f32) {
        // 1. Spinning Neon Target Reticle under the creep
        if p < 0.78 {
            let ret_fade = if p > 0.62 { (0.78 - p) / 0.16 } else { (p * 8.0).min(1.0) };
            let rm = Mat4::from_translation(Vec3::new(creep.x, creep.y - 0.30 * s, 0.0))
                * Mat4::from_scale(Vec3::new(1.0, 0.45, 1.0))
                * Mat4::from_rotation_z(time * 3.5);
            self.push_wire_circle_xy(rm, 0.66 * s, 28, [1.0, 0.52, 0.12], 2.2, 0.96 * ret_fade);
            self.push_wire_circle_xy(rm, 0.42 * s, 24, [0.08, 0.96, 1.0], 2.0, 0.92 * ret_fade);
            // Crosshair ticks
            for i in 0..4 {
                let a = (i as f32) * PI * 0.5 + time * 3.5;
                let p0 = Vec3::new(creep.x + a.cos() * 0.30 * s, creep.y - 0.30 * s + a.sin() * 0.13 * s, 0.02);
                let p1 = Vec3::new(creep.x + a.cos() * 0.80 * s, creep.y - 0.30 * s + a.sin() * 0.36 * s, 0.02);
                self.push_line_xform(Mat4::IDENTITY, p0, p1, [1.0, 0.62, 0.16], 2.0, 0.95 * ret_fade);
            }
        }

        // 2. Advancing Line of 7 Sequential Digital Depth-Charge Eruptions racing to the creep!
        let pulses = 7;
        for i in 0..pulses {
            let frac = (i as f32 + 1.0) / (pulses as f32 + 0.5);
            let trigger_p = 0.16 + frac * 0.42;
            let age = ((p - trigger_p) / 0.24).clamp(0.0, 1.0);
            if age <= 0.0 || age >= 1.0 {
                continue;
            }
            let pos = origin.lerp(creep, frac);
            let arc = 4.0 * age * (1.0 - age);
            let h = (0.62 + frac * 0.72) * s * arc;
            let r = (0.16 + frac * 0.09) * s * (1.0 - age * 0.35);
            let base = Vec3::new(pos.x, pos.y - 0.34 * s, 0.02);
            let top = base + Vec3::new(0.0, h, 0.06);

            let rm = Mat4::from_translation(base) * Mat4::from_scale(Vec3::new(1.0, 0.42, 1.0));
            self.push_wire_circle_xy(rm, r * 1.4, 16, [0.08, 0.96, 1.0], 1.9, 0.90 * (1.0 - age * 0.4));
            for k in 0..6 {
                let a = (k as f32 / 6.0) * TAU;
                let bp = base + Vec3::new(a.cos() * r, a.sin() * r * 0.4, 0.0);
                let col = if k % 2 == 0 { [0.08, 0.96, 1.0] } else { [1.0, 0.56, 0.14] };
                self.push_line_xform(Mat4::IDENTITY, bp, top, col, 2.0, 0.92 * (1.0 - age * 0.4));
            }
            self.push_spark_2d(top.truncate(), 0.026 * s, [1.0, 0.82, 0.28], 2.3, 0.96 * (1.0 - age * 0.4));
        }

        // 3. Massive Final Digital Depth-Charge Detonation Pillar & Shockwave under the Creep!
        if p >= 0.56 && p <= 0.96 {
            let bp = ((p - 0.56) / 0.40).clamp(0.0, 1.0);
            let fade = (1.0 - bp).powf(1.2);
            let burst_h = 2.05 * s * (bp * 4.5).min(1.0) * (1.0 - bp * 0.30);
            let base = Vec3::new(creep.x, creep.y - 0.34 * s, 0.06);
            let top = base + Vec3::new(0.0, burst_h, 0.06);

            // Sheer glowing explosion vortex + neon wireframe detonation ribs
            self.push_holo_cylinder(Mat4::IDENTITY, base, top, 0.36 * s * fade, 0.08 * s, 10, [0.08, 0.96, 1.0], 0.65 * fade, 2.4);
            for k in 0..10 {
                let a = (k as f32 / 10.0) * TAU + time * 4.0;
                let bp0 = base + Vec3::new(a.cos() * 0.38 * s * fade, a.sin() * 0.16 * s * fade, 0.0);
                let col = if k % 3 == 0 { [1.0, 0.62, 0.16] } else { [0.10, 0.98, 1.0] };
                self.push_line_xform(Mat4::IDENTITY, bp0, top, col, 2.2, 0.96 * fade);
            }
            // Double expanding neon ground shockwave rings
            let ring_r = (0.48 + bp * 1.55) * s;
            let rm = Mat4::from_translation(base) * Mat4::from_scale(Vec3::new(1.0, 0.44, 1.0));
            self.push_wire_circle_xy(rm, ring_r, 36, [0.10, 0.98, 1.0], 2.2, 0.96 * fade);
            self.push_wire_circle_xy(rm, ring_r * 0.72, 28, [1.0, 0.58, 0.16], 2.0, 0.92 * fade);
            // Radial explosion stardust burst
            for k in 0..18 {
                let a = (k as f32 / 18.0) * TAU;
                let sp = base.truncate() + Vec2::new(a.cos() * ring_r * 0.9, bp * burst_h * 0.65 + a.sin() * 0.25 * s);
                let col = if k % 2 == 0 { [1.0, 0.74, 0.24] } else { [0.12, 0.98, 1.0] };
                self.push_spark_2d(sp, 0.024 * s * fade, col, 2.2, 0.95 * fade);
            }
        }
    }

    /// Digital Holographic Crimson Minion Creep (neon wireframe robe, pointed wizard hood,
    /// glowing eyes, staff & neon red health bar!).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_digital_creep(
        &mut self,
        pos: Vec2,
        air_height: f32,
        spin: f32,
        facing: f32,
        hp_frac: f32,
        opacity: f32,
        s: f32,
        time: f32,
    ) {
        if opacity <= 0.01 {
            return;
        }
        let waddle = if air_height < 0.01 { (time * 12.0).sin() * 0.06 * s } else { 0.0 };
        let m = Mat4::from_translation(Vec3::new(pos.x, pos.y + air_height + waddle, 0.14))
            * Mat4::from_rotation_z(spin)
            * Mat4::from_scale(Vec3::splat(s));

        let neon_red = [1.00, 0.20, 0.26];
        let neon_gold = [1.00, 0.78, 0.22];
        let eye_yellow = [1.00, 0.94, 0.28];

        // Sheer Fresnel holographic crimson robe + crisp wireframe borders
        self.push_holo_cylinder(m, Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.0, 0.28, 0.0), 0.44, 0.22, 10, neon_red, 0.75 * opacity, 2.8);
        self.push_wire_limb(m, Vec3::new(0.0, -0.58, 0.0), Vec3::new(0.0, 0.28, 0.0), 0.44, 0.22, neon_red, neon_gold, 1.55);
        self.push_wire_ring(m * Mat4::from_translation(Vec3::new(0.0, -0.58, 0.0)), 0.44, 0.44, 14, neon_red, 1.65, 0.95 * opacity);
        self.push_wire_ring(m * Mat4::from_translation(Vec3::new(0.0, 0.18, 0.0)), 0.30, 0.30, 14, neon_gold, 1.65, 0.95 * opacity);

        // Pointed digital wizard hood silhouette
        let hood_tip = Vec3::new(-facing * 0.30, 0.90, 0.0);
        for k in 0..8 {
            let a = (k as f32 / 8.0) * TAU;
            let base = Vec3::new(a.cos() * 0.28, 0.36, a.sin() * 0.28);
            self.push_line_xform(m, base, hood_tip, neon_red, 1.60, 0.95 * opacity);
        }
        self.push_wire_ring(m * Mat4::from_translation(Vec3::new(0.0, 0.36, 0.0)), 0.28, 0.28, 12, neon_red, 1.55, 0.92 * opacity);

        // Glowing minion eyes & caster staff orb
        for &ez in &[-0.08_f32, 0.08_f32] {
            let ep = (m * Vec3::new(facing * 0.22, 0.34, ez).extend(1.0)).truncate();
            self.push_spark_2d(ep.truncate(), 0.06 * s, eye_yellow, 2.2, opacity);
        }
        self.push_line_xform(m, Vec3::new(facing * 0.38, -0.45, 0.08), Vec3::new(facing * 0.48, 0.56, 0.08), neon_gold, 1.65, 0.95 * opacity);
        let orb = (m * Vec3::new(facing * 0.48, 0.60, 0.08).extend(1.0)).truncate();
        self.push_spark_2d(orb.truncate(), 0.11 * s, [1.0, 0.36, 0.20], 2.2, opacity);

        // Crisp Digital Neon Health Bar above the creep!
        let bar_y = pos.y + air_height + 1.18 * s;
        let bar_w = 1.00 * s;
        let bar_h = 0.11 * s;
        let hw = bar_w * 0.5;
        let hh = bar_h * 0.5;
        let b0 = Vec3::new(pos.x - hw, bar_y - hh, 0.25);
        let b1 = Vec3::new(pos.x + hw, bar_y - hh, 0.25);
        let b2 = Vec3::new(pos.x + hw, bar_y + hh, 0.25);
        let b3 = Vec3::new(pos.x - hw, bar_y + hh, 0.25);
        self.push_line_xform(Mat4::IDENTITY, b0, b1, neon_red, 1.6, 0.95 * opacity);
        self.push_line_xform(Mat4::IDENTITY, b1, b2, neon_red, 1.6, 0.95 * opacity);
        self.push_line_xform(Mat4::IDENTITY, b2, b3, neon_red, 1.6, 0.95 * opacity);
        self.push_line_xform(Mat4::IDENTITY, b3, b0, neon_red, 1.6, 0.95 * opacity);
        if hp_frac > 0.01 {
            let fill_w = (bar_w - 0.03 * s) * hp_frac;
            let fill_x = pos.x - (bar_w - 0.03 * s - fill_w) * 0.5;
            self.push_vfx_quad_2d(Vec2::new(fill_x, bar_y), fill_w, bar_h - 0.03 * s, neon_red, 1.65, 0.92 * opacity);
        }
    }

    // --- Digital Holographic Geometric Helpers ---

    pub(crate) fn push_line_xform(&mut self, xform: Mat4, a: Vec3, b: Vec3, color: [f32; 3], glow: f32, alpha: f32) {
        let pa = (xform * a.extend(1.0)).truncate();
        let pb = (xform * b.extend(1.0)).truncate();
        let props = [glow.max(0.6), alpha, 0.0, 1.0];
        self.line_verts.push(NautilusVertex {
            position: pa.to_array(),
            normal: [0.0, 0.0, 1.0],
            color,
            props,
        });
        self.line_verts.push(NautilusVertex {
            position: pb.to_array(),
            normal: [0.0, 0.0, 1.0],
            color,
            props,
        });
    }

    pub(crate) fn push_wire_ring(&mut self, xform: Mat4, rx: f32, rz: f32, segs: usize, color: [f32; 3], glow: f32, alpha: f32) {
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let p0 = Vec3::new(a0.cos() * rx, 0.0, a0.sin() * rz);
            let p1 = Vec3::new(a1.cos() * rx, 0.0, a1.sin() * rz);
            self.push_line_xform(xform, p0, p1, color, glow, alpha);
        }
    }

    pub(crate) fn push_wire_circle_xy(&mut self, xform: Mat4, r: f32, segs: usize, color: [f32; 3], glow: f32, alpha: f32) {
        self.push_wire_ellipse_xy(xform, r, r, segs, color, glow, alpha);
    }

    pub(crate) fn push_wire_ellipse_xy(&mut self, xform: Mat4, rx: f32, ry: f32, segs: usize, color: [f32; 3], glow: f32, alpha: f32) {
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let p0 = Vec3::new(a0.cos() * rx, a0.sin() * ry, 0.0);
            let p1 = Vec3::new(a1.cos() * rx, a1.sin() * ry, 0.0);
            self.push_line_xform(xform, p0, p1, color, glow, alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_wire_limb(&mut self, xform: Mat4, a: Vec3, b: Vec3, ra: f32, rb: f32, col_a: [f32; 3], col_b: [f32; 3], glow: f32) {
        let axis = b - a;
        let len = axis.length();
        if len < 1e-5 {
            return;
        }
        let up = axis / len;
        let ref_v = if up.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = up.cross(ref_v).normalize();
        let v = up.cross(u).normalize();
        // Sleek 4-rib silhouette + smooth 10-segment circular cuffs (cleaner, less visual clutter!)
        for i in 0..4 {
            let th = (i as f32 / 4.0) * TAU + 0.35;
            let dir = u * th.cos() + v * th.sin();
            self.push_line_xform(xform, a + dir * ra, b + dir * rb, col_a, glow, 0.88);
        }
        let ring_segs = 10;
        for i in 0..ring_segs {
            let th0 = (i as f32 / ring_segs as f32) * TAU;
            let th1 = ((i + 1) as f32 / ring_segs as f32) * TAU;
            let d0 = u * th0.cos() + v * th0.sin();
            let d1 = u * th1.cos() + v * th1.sin();
            self.push_line_xform(xform, a + d0 * ra, a + d1 * ra, col_b, glow * 0.80, 0.70);
            self.push_line_xform(xform, b + d0 * rb, b + d1 * rb, col_b, glow * 0.80, 0.70);
        }
    }

    /// Crisp 4-point starlight digital particle rendered in `vfx_verts`.
    pub(crate) fn push_spark_2d(&mut self, center: Vec2, radius: f32, color: [f32; 3], glow: f32, alpha: f32) {
        let base = self.vfx_verts.len() as u32;
        let z = 0.22;
        let props = [glow.max(0.8), alpha, 0.0, 1.0];
        let pts = [
            [center.x, center.y + radius, z],
            [center.x + radius, center.y, z],
            [center.x, center.y - radius, z],
            [center.x - radius, center.y, z],
        ];
        for p in pts {
            self.vfx_verts.push(NautilusVertex {
                position: p,
                normal: [0.0, 0.0, 1.0],
                color,
                props,
            });
        }
        self.vfx_indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub(crate) fn push_vfx_quad_2d(&mut self, center: Vec2, w: f32, h: f32, color: [f32; 3], glow: f32, alpha: f32) {
        let base = self.vfx_verts.len() as u32;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let props = [glow.max(0.8), alpha, 0.0, 1.0];
        for &(dx, dy) in &[(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)] {
            self.vfx_verts.push(NautilusVertex {
                position: [center.x + dx, center.y + dy, 0.26],
                normal: [0.0, 0.0, 1.0],
                color,
                props,
            });
        }
        self.vfx_indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub(crate) fn push_holo_quad(&mut self, xform: Mat4, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: [f32; 3], alpha: f32) {
        let base = self.solid_verts.len() as u32;
        let props = [0.0, alpha, 0.8, 2.2];
        for p in [a, b, c, d] {
            let wp = (xform * p.extend(1.0)).truncate();
            self.solid_verts.push(NautilusVertex {
                position: wp.to_array(),
                normal: [0.0, 0.0, 1.0],
                color,
                props,
            });
        }
        self.solid_indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_holo_ellipsoid(&mut self, xform: Mat4, radii: Vec3, segs: usize, rings: usize, color: [f32; 3], alpha: f32, rim_pow: f32) {
        let base = self.solid_verts.len() as u32;
        let props = [0.0, alpha, 1.0, rim_pow];
        for r in 0..=rings {
            let phi = (r as f32 / rings as f32) * PI;
            let sp = phi.sin();
            let cp = phi.cos();
            for s in 0..=segs {
                let th = (s as f32 / segs as f32) * TAU;
                let dir = Vec3::new(sp * th.cos(), cp, sp * th.sin());
                let p = (xform * (dir * radii).extend(1.0)).truncate();
                let n = (xform * dir.extend(0.0)).truncate().normalize_or_zero();
                self.solid_verts.push(NautilusVertex {
                    position: p.to_array(),
                    normal: n.to_array(),
                    color,
                    props,
                });
            }
        }
        let stride = (segs + 1) as u32;
        for r in 0..rings as u32 {
            for s in 0..segs as u32 {
                let i0 = base + r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                self.solid_indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_holo_cylinder(&mut self, xform: Mat4, a: Vec3, b: Vec3, ra: f32, rb: f32, segs: usize, color: [f32; 3], alpha: f32, rim_pow: f32) {
        let axis = b - a;
        let len = axis.length();
        if len < 1e-5 {
            return;
        }
        let up = axis / len;
        let ref_v = if up.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = up.cross(ref_v).normalize();
        let v = up.cross(u).normalize();

        let base = self.solid_verts.len() as u32;
        let props = [0.0, alpha, 1.0, rim_pow];
        for i in 0..=segs {
            let th = (i as f32 / segs as f32) * TAU;
            let radial = u * th.cos() + v * th.sin();
            let pa = (xform * (a + radial * ra).extend(1.0)).truncate();
            let pb = (xform * (b + radial * rb).extend(1.0)).truncate();
            let n = (xform * radial.extend(0.0)).truncate().normalize_or_zero();
            self.solid_verts.push(NautilusVertex {
                position: pa.to_array(),
                normal: n.to_array(),
                color,
                props,
            });
            self.solid_verts.push(NautilusVertex {
                position: pb.to_array(),
                normal: n.to_array(),
                color,
                props,
            });
        }
        for i in 0..segs as u32 {
            let k = base + i * 2;
            self.solid_indices.extend_from_slice(&[k, k + 1, k + 2, k + 1, k + 3, k + 2]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_vfx_ellipsoid(&mut self, xform: Mat4, radii: Vec3, segs: usize, rings: usize, color: [f32; 3], glow: f32, alpha: f32) {
        let base = self.vfx_verts.len() as u32;
        let props = [glow.max(0.8), alpha, 0.0, 1.0];
        for r in 0..=rings {
            let phi = (r as f32 / rings as f32) * PI;
            let sp = phi.sin();
            let cp = phi.cos();
            for s in 0..=segs {
                let th = (s as f32 / segs as f32) * TAU;
                let dir = Vec3::new(sp * th.cos(), cp, sp * th.sin());
                let p = (xform * (dir * radii).extend(1.0)).truncate();
                self.vfx_verts.push(NautilusVertex {
                    position: p.to_array(),
                    normal: [0.0, 0.0, 1.0],
                    color,
                    props,
                });
            }
        }
        let stride = (segs + 1) as u32;
        for r in 0..rings as u32 {
            for s in 0..segs as u32 {
                let i0 = base + r * stride + s;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                self.vfx_indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_vfx_cone(&mut self, xform: Mat4, a: Vec3, b: Vec3, ra: f32, rb: f32, segs: usize, color: [f32; 3], glow: f32, alpha: f32) {
        let axis = b - a;
        let len = axis.length();
        if len < 1e-5 {
            return;
        }
        let up = axis / len;
        let ref_v = if up.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let u = up.cross(ref_v).normalize();
        let v = up.cross(u).normalize();

        let base = self.vfx_verts.len() as u32;
        for i in 0..=segs {
            let th = (i as f32 / segs as f32) * TAU;
            let radial = u * th.cos() + v * th.sin();
            let pa = (xform * (a + radial * ra).extend(1.0)).truncate();
            let pb = (xform * (b + radial * rb).extend(1.0)).truncate();
            self.vfx_verts.push(NautilusVertex {
                position: pa.to_array(),
                normal: [0.0, 0.0, 1.0],
                color,
                props: [glow.max(0.8), alpha, 0.0, 1.0],
            });
            self.vfx_verts.push(NautilusVertex {
                position: pb.to_array(),
                normal: [0.0, 0.0, 1.0],
                color,
                props: [glow.max(0.8), alpha * 0.08, 0.0, 1.0],
            });
        }
        for i in 0..segs as u32 {
            let k = base + i * 2;
            self.vfx_indices.extend_from_slice(&[k, k + 1, k + 2, k + 1, k + 3, k + 2]);
        }
    }
}
