//! Procedural Mode A (2D side-view) holographic whale silhouette, articulated
//! skeleton, curved ribcage, pectoral flipper, and crescent tail flukes.
//!
//! The whale faces right (`+X`), uses curved pseudo-3D normals across its body
//! strip so the Fresnel holographic shader produces luminous blue-white edges
//! and a translucent interior where the glowing spine and 16 curved ribs shine
//! cleanly through.

use std::f32::consts::PI;

use glam::Vec3;

use crate::renderer::whale_3d::{lerp_color, push_line, whale_profile, MeshVertex, WhaleGeometry};

/// Evaluate a point on the side-view pectoral flipper (`u` in `[0, 1]`, `v` in `[-1, 1]`).
pub fn fin_2d_point(u: f32, v: f32, is_back: bool) -> Vec3 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(-1.0, 1.0);
    let chord = 0.085 * (1.0 - 0.72 * u.powf(1.3)) * (0.68 + 0.32 * (u * PI).sin());
    let scale = if is_back { 0.78 } else { 1.0 };
    let x = 0.32 - 0.50 * u.powf(1.08) * scale + v * chord;
    let y = -0.10 - 0.21 * u.powf(0.94) * scale + if is_back { 0.03 } else { 0.0 };
    let z = if is_back { -0.06 } else { 0.06 };
    Vec3::new(x, y, z)
}

/// Evaluate a point on the side-view angled crescent tail flukes (`s` in `[-1, 1]`
/// lower->upper lobe, `c` in `[-1, 1]` trailing->leading).
pub fn fluke_2d_point(s: f32, c: f32) -> Vec3 {
    let a = s.abs().clamp(0.0, 1.0);
    let notch = (-(a * a) / 0.04).exp() * 0.055;
    let chord = (0.145 * (1.0 - 0.74 * a.powf(1.4)) - notch * (1.0 - c) * 0.5).max(0.012);
    let sweep_back = 0.21 * a.powf(1.3);

    // Slight graceful banking tilt so both crescent lobes read unmistakably in side view
    let x = -0.78 - sweep_back + c * chord * 0.5;
    let y = s * 0.27 + 0.02 * (1.0 - a);
    let z = s * 0.05;
    Vec3::new(x, y, z)
}

/// Build Mode A (2D side-view) whale silhouette mesh, skeletal lines, ribs,
/// skull, wireframe contours, and flippers.
pub fn build_whale_2d() -> WhaleGeometry {
    let mut mesh_vertices = Vec::with_capacity(2048);
    let mut mesh_indices = Vec::with_capacity(8192);
    let mut skeleton_vertices = Vec::with_capacity(4096);

    // 1. Translucent Side-View Body Mesh with Spherical-Arc Normals for Rim Glow
    let cols: usize = 64;
    let rows: usize = 12;
    let base = mesh_vertices.len() as u32;

    for ic in 0..=cols {
        let t = (ic as f32 / cols as f32) * 0.90;
        let p = whale_profile(t);
        for ir in 0..=rows {
            let v = -1.0 + 2.0 * (ir as f32 / rows as f32); // -1 = belly, +1 = dorsal edge
            let y = if v >= 0.0 {
                p.y_bot * 0.0 + (p.y_top + p.y_bot) * 0.5 + v * (p.y_top - p.y_bot) * 0.5
            } else {
                (p.y_top + p.y_bot) * 0.5 + v * (p.y_top - p.y_bot) * 0.5
            };
            // Pseudo-3D cylindrical normal: +Z in middle, pointing toward +/-Y at contour edges
            let nz = (1.0 - v * v).max(0.02).sqrt();
            let ny = v;
            let nx = if t < 0.05 { 0.7 } else { 0.0 };
            let normal = Vec3::new(nx, ny, nz).normalize();

            mesh_vertices.push(MeshVertex {
                position: [p.x, y, 0.0],
                normal: normal.to_array(),
                meta: [t, 0.0, 1.0],
            });
        }
    }

    let stride = (rows + 1) as u32;
    for ic in 0..cols as u32 {
        for ir in 0..rows as u32 {
            let i0 = base + ic * stride + ir;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            mesh_indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }

    // 2. Side-View Crescent Tail Flukes Mesh
    let fl_s: usize = 20;
    let fl_c: usize = 6;
    let fl_base = mesh_vertices.len() as u32;
    for is in 0..=fl_s {
        let s = -1.0 + 2.0 * (is as f32 / fl_s as f32);
        for ic in 0..=fl_c {
            let c = -1.0 + 2.0 * (ic as f32 / fl_c as f32);
            let pos = fluke_2d_point(s, c);
            let edge = s.abs().max(c.abs());
            let normal = Vec3::new(c * 0.5, s * 0.6, (1.0 - edge * edge * 0.85).max(0.08).sqrt())
                .normalize();
            mesh_vertices.push(MeshVertex {
                position: pos.to_array(),
                normal: normal.to_array(),
                meta: [0.92, 0.0, 0.92],
            });
        }
    }
    let fl_stride = (fl_c + 1) as u32;
    for is in 0..fl_s as u32 {
        for ic in 0..fl_c as u32 {
            let i0 = fl_base + is * fl_stride + ic;
            let i1 = i0 + 1;
            let i2 = i0 + fl_stride;
            let i3 = i2 + 1;
            mesh_indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }

    // 3. Side-View Pectoral Flippers (Foreground + Soft Background Flipper)
    for &is_back in &[true, false] {
        let fu: usize = 14;
        let fv: usize = 6;
        let f_base = mesh_vertices.len() as u32;
        let part_id = if is_back { -1.0 } else { 1.0 };
        let alpha_scale = if is_back { 0.52 } else { 0.92 };
        for iu in 0..=fu {
            let u = iu as f32 / fu as f32;
            for iv in 0..=fv {
                let v = -1.0 + 2.0 * (iv as f32 / fv as f32);
                let pos = fin_2d_point(u, v, is_back);
                let nz = (1.0 - v * v * 0.88).max(0.1).sqrt();
                let normal = Vec3::new(v * 0.5, -0.3 * u, nz).normalize();
                mesh_vertices.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.34 + u * 0.14, part_id, alpha_scale],
                });
            }
        }
        let f_stride = (fv + 1) as u32;
        for iu in 0..fu as u32 {
            for iv in 0..fv as u32 {
                let i0 = f_base + iu * f_stride + iv;
                let i1 = i0 + 1;
                let i2 = i0 + f_stride;
                let i3 = i2 + 1;
                mesh_indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
            }
        }
    }

    // 4. Glowing Holographic Skeleton & Neon Wireframe
    let spine_col = [0.78, 0.99, 1.0];
    let rib_bright = [0.38, 0.95, 1.0];
    let rib_deep = [0.08, 0.62, 1.0];
    let wire_col = [0.08, 0.84, 1.0];
    let skull_col = [0.68, 0.97, 1.0];

    // Dorsal & Ventral Outer Neon Contour Lines + Interior Flow Streamlines
    let contour_steps = 60;
    for s in 0..contour_steps {
        let t0 = (s as f32 / contour_steps as f32) * 0.89;
        let t1 = ((s + 1) as f32 / contour_steps as f32) * 0.89;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        // Bright dorsal edge
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_top, 0.02),
            Vec3::new(p1.x, p1.y_top, 0.02),
            rib_bright,
            rib_bright,
            t0,
            t1,
            0.0,
            1.15,
        );
        // Bright ventral edge
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_bot, 0.02),
            Vec3::new(p1.x, p1.y_bot, 0.02),
            wire_col,
            wire_col,
            t0,
            t1,
            0.0,
            1.0,
        );

        // Subtle interior holographic wireframe streamlines (2 curves)
        for &frac in &[0.32_f32, 0.66_f32] {
            let y0 = p0.y_bot + (p0.y_top - p0.y_bot) * frac;
            let y1 = p1.y_bot + (p1.y_top - p1.y_bot) * frac;
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, y0, 0.01),
                Vec3::new(p1.x, y1, 0.01),
                wire_col,
                rib_deep,
                t0,
                t1,
                0.0,
                0.42,
            );
        }
    }

    // Ventral Throat Pleats (signature humpback grooves under the jaw/chest)
    for g in 0..5 {
        let frac = 0.06 + g as f32 * 0.055;
        for s in 0..18 {
            let t0 = 0.06 + (s as f32 / 18.0) * 0.36;
            let t1 = 0.06 + ((s + 1) as f32 / 18.0) * 0.36;
            let p0 = whale_profile(t0);
            let p1 = whale_profile(t1);
            let y0 = p0.y_bot + (p0.y_top - p0.y_bot) * frac;
            let y1 = p1.y_bot + (p1.y_top - p1.y_bot) * frac;
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, y0, 0.03),
                Vec3::new(p1.x, y1, 0.03),
                wire_col,
                rib_deep,
                t0,
                t1,
                0.0,
                0.65,
            );
        }
    }

    // Articulated Vertebral Column + Dorsal Neural Spines
    let spine_steps = 52;
    for i in 0..spine_steps {
        let t0 = 0.14 + (i as f32 / spine_steps as f32) * 0.76;
        let t1 = 0.14 + ((i + 1) as f32 / spine_steps as f32) * 0.76;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        for &dy in &[-0.004_f32, 0.004_f32] {
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y + dy, 0.04),
                Vec3::new(p1.x, p1.spine_y + dy, 0.04),
                spine_col,
                spine_col,
                t0,
                t1,
                0.0,
                1.40,
            );
        }

        if i % 2 == 0 {
            let neural_h = 0.046 * (1.0 - (t0 - 0.14) * 0.72).max(0.18);
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y, 0.04),
                Vec3::new(p0.x - 0.018, p0.spine_y + neural_h, 0.04),
                spine_col,
                rib_bright,
                t0,
                t0,
                0.0,
                1.10,
            );
            // Ventral chevron ticks toward tail
            if t0 > 0.56 {
                let chev = 0.030 * (1.0 - (t0 - 0.56) * 1.4).max(0.15);
                push_line(
                    &mut skeleton_vertices,
                    Vec3::new(p0.x, p0.spine_y, 0.04),
                    Vec3::new(p0.x - 0.014, p0.spine_y - chev, 0.04),
                    rib_bright,
                    rib_deep,
                    t0,
                    t0,
                    0.0,
                    0.85,
                );
            }
        }
    }

    // 16 Curved Thoracic Ribs (foreground bright + subtle depth-offset far-side ribs)
    let rib_count = 16;
    for r in 0..rib_count {
        let u = r as f32 / (rib_count - 1) as f32;
        let t = 0.25 + u * 0.34;
        let p = whale_profile(t);
        let depth_scale = (0.58 + 0.42 * (u * PI).sin()).min(1.0);
        let segs = 12;

        for &layer in &[0.0_f32, 1.0_f32] {
            let is_near = layer > 0.5;
            let x_bow = if is_near { -0.052 } else { -0.026 };
            let glow_mult = if is_near { 1.30 } else { 0.55 };
            let z = if is_near { 0.05 } else { -0.02 };

            let mut prev = Vec3::new(p.x, p.spine_y, z);
            for s in 1..=segs {
                let a = s as f32 / segs as f32;
                let rx = p.x + x_bow * (a * PI * 0.85).sin() * depth_scale;
                let ry = p.spine_y - (p.spine_y - p.y_bot) * 0.86 * a.powf(0.95) * depth_scale;
                let cur = Vec3::new(rx, ry, z);

                let c0 = lerp_color(rib_bright, rib_deep, (s - 1) as f32 / segs as f32);
                let c1 = lerp_color(rib_bright, rib_deep, a);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    c0,
                    c1,
                    t,
                    t,
                    0.0,
                    glow_mult * (1.0 - a * 0.28),
                );
                prev = cur;
            }
        }
    }

    // Skull, Upper Rostrum, Lower Jaw, & Eye Ring
    let mut prev_u = Vec3::new(0.98, 0.01, 0.04);
    let mut prev_l = Vec3::new(0.96, -0.02, 0.04);
    for i in 1..=12 {
        let f = i as f32 / 12.0;
        let t = f * 0.24;
        let p = whale_profile(t);
        let cur_u = Vec3::new(p.x, p.y_top * 0.68, 0.04);
        let cur_l = Vec3::new(p.x, p.y_bot * 0.72, 0.04);
        push_line(
            &mut skeleton_vertices,
            prev_u,
            cur_u,
            skull_col,
            skull_col,
            t,
            t,
            0.0,
            1.30,
        );
        push_line(
            &mut skeleton_vertices,
            prev_l,
            cur_l,
            rib_bright,
            rib_deep,
            t,
            t,
            0.0,
            1.15,
        );
        prev_u = cur_u;
        prev_l = cur_l;
    }

    // Glowing Eye Ring
    let eye_center = Vec3::new(0.57, -0.015, 0.06);
    for i in 0..10 {
        let a0 = (i as f32 / 10.0) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / 10.0) * std::f32::consts::TAU;
        push_line(
            &mut skeleton_vertices,
            eye_center + Vec3::new(a0.cos() * 0.018, a0.sin() * 0.014, 0.0),
            eye_center + Vec3::new(a1.cos() * 0.018, a1.sin() * 0.014, 0.0),
            spine_col,
            spine_col,
            0.21,
            0.21,
            0.0,
            1.5,
        );
    }

    // Pectoral Flipper Outline & Phalange Bone Rays
    for &is_back in &[true, false] {
        let part_id = if is_back { -1.0 } else { 1.0 };
        let g = if is_back { 0.55 } else { 1.15 };
        for &v in &[-1.0_f32, 1.0_f32] {
            let mut prev = fin_2d_point(0.0, v, is_back);
            for i in 1..=12 {
                let u = i as f32 / 12.0;
                let cur = fin_2d_point(u, v, is_back);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    rib_bright,
                    wire_col,
                    0.34,
                    0.46,
                    part_id,
                    g,
                );
                prev = cur;
            }
        }
        if !is_back {
            for ray in 0..4 {
                let v = -0.6 + (ray as f32 / 3.0) * 1.2;
                let mut prev = fin_2d_point(0.0, v * 0.35, false);
                for i in 1..=8 {
                    let u = (i as f32 / 8.0) * 0.88;
                    let cur = fin_2d_point(u, v, false);
                    push_line(
                        &mut skeleton_vertices,
                        prev,
                        cur,
                        skull_col,
                        rib_bright,
                        0.34,
                        0.46,
                        1.0,
                        1.0,
                    );
                    prev = cur;
                }
            }
        }
    }

    // Tail Flukes Outline & Rays
    for &c in &[-1.0_f32, 1.0_f32] {
        let mut prev = fluke_2d_point(-1.0, c);
        for i in 1..=20 {
            let s = -1.0 + 2.0 * (i as f32 / 20.0);
            let cur = fluke_2d_point(s, c);
            push_line(
                &mut skeleton_vertices,
                prev,
                cur,
                rib_bright,
                wire_col,
                0.92,
                0.96,
                0.0,
                1.10,
            );
            prev = cur;
        }
    }

    WhaleGeometry {
        mesh_vertices,
        mesh_indices,
        skeleton_vertices,
    }
}
