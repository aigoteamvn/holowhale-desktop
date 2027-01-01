//! Procedural Mode A (2D side-view) sleek holographic whale matching the
//! reference silhouette: elongated pointed rostrum, luminous turquoise-cyan
//! ventral throat/jawline, cobalt-blue dorsal fin & high-arched tail flukes,
//! long swept pectoral flipper, and delicate internal spine & ribs.

use std::f32::consts::PI;

use glam::Vec3;

use crate::renderer::whale_3d::{lerp_color, push_line, whale_profile, MeshVertex, WhaleGeometry};

/// Evaluate a point on the long swept side-view pectoral flipper (`u` in `[0, 1]`, `v` in `[-1, 1]`).
pub fn fin_2d_point(u: f32, v: f32, is_back: bool) -> Vec3 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(-1.0, 1.0);
    let chord = 0.064 * (1.0 - 0.78 * u.powf(1.25)) * (0.65 + 0.35 * (u * PI).sin());
    let scale = if is_back { 0.72 } else { 1.0 };
    // Sweeps gracefully downward and backward like a real humpback flipper
    let x = 0.42 - 0.48 * u.powf(1.06) * scale + v * chord;
    let y = -0.105 - 0.27 * u.powf(0.95) * scale + if is_back { 0.03 } else { 0.0 };
    let z = if is_back { -0.05 } else { 0.05 };
    Vec3::new(x, y, z)
}

/// Evaluate a point on the graceful arched side-view tail flukes
/// (`s` in `[-1, 1]` lower->upper lobe, `c` in `[-1, 1]` trailing->leading).
pub fn fluke_2d_point(s: f32, c: f32) -> Vec3 {
    let a = s.abs().clamp(0.0, 1.0);
    let notch = (-(a * a) / 0.04).exp() * 0.042;
    let chord = (0.115 * (1.0 - 0.76 * a.powf(1.38)) - notch * (1.0 - c) * 0.5).max(0.009);
    let sweep_back = 0.16 * a.powf(1.28);

    // High-arched graceful fluke silhouette lifted cleanly at the slender tail stock
    let x = -0.82 - sweep_back + c * chord * 0.5 + 0.025 * s;
    let y = 0.062 + s * 0.21 + 0.055 * a;
    let z = s * 0.04;
    Vec3::new(x, y, z)
}

/// Build Mode A (2D side-view) sleek whale silhouette mesh, glowing cyan jaw,
/// cobalt dorsal fin & flukes, delicate skeleton, ribs, and pectoral flippers.
pub fn build_whale_2d() -> WhaleGeometry {
    let mut mesh_vertices = Vec::with_capacity(2048);
    let mut mesh_indices = Vec::with_capacity(8192);
    let mut skeleton_vertices = Vec::with_capacity(4096);

    // 1. Ultra-Sheer Translucent Side-View Body Mesh with Sharp Fresnel Rim Normals
    let cols: usize = 68;
    let rows: usize = 12;
    let base = mesh_vertices.len() as u32;

    for ic in 0..=cols {
        let t = (ic as f32 / cols as f32) * 0.91;
        let p = whale_profile(t);
        let y_mid = 0.5 * (p.y_top + p.y_bot);
        let y_rad = 0.5 * (p.y_top - p.y_bot);
        for ir in 0..=rows {
            let v = -1.0 + 2.0 * (ir as f32 / rows as f32);
            let y = y_mid + v * y_rad;
            let nz = (1.0 - v * v).max(0.015).sqrt();
            let ny = v;
            let nx = if t < 0.05 { 0.72 } else { 0.0 };
            let normal = Vec3::new(nx, ny, nz).normalize();

            mesh_vertices.push(MeshVertex {
                position: [p.x, y, 0.0],
                normal: normal.to_array(),
                meta: [t, 0.0, 0.95],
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

    // 2. Side-View Arched Crescent Tail Flukes Mesh
    let fl_s: usize = 20;
    let fl_c: usize = 6;
    let fl_base = mesh_vertices.len() as u32;
    for is in 0..=fl_s {
        let s = -1.0 + 2.0 * (is as f32 / fl_s as f32);
        for ic in 0..=fl_c {
            let c = -1.0 + 2.0 * (ic as f32 / fl_c as f32);
            let pos = fluke_2d_point(s, c);
            let edge = s.abs().max(c.abs());
            let normal = Vec3::new(c * 0.5, s * 0.6, (1.0 - edge * edge * 0.88).max(0.06).sqrt())
                .normalize();
            mesh_vertices.push(MeshVertex {
                position: pos.to_array(),
                normal: normal.to_array(),
                meta: [0.92, 0.0, 0.85],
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

    // 3. Long Swept Pectoral Flippers (Foreground + Ghostly Background Flipper)
    for &is_back in &[true, false] {
        let fu: usize = 14;
        let fv: usize = 6;
        let f_base = mesh_vertices.len() as u32;
        let part_id = if is_back { -1.0 } else { 1.0 };
        let alpha_scale = if is_back { 0.35 } else { 0.82 };
        for iu in 0..=fu {
            let u = iu as f32 / fu as f32;
            for iv in 0..=fv {
                let v = -1.0 + 2.0 * (iv as f32 / fv as f32);
                let pos = fin_2d_point(u, v, is_back);
                let nz = (1.0 - v * v * 0.90).max(0.08).sqrt();
                let normal = Vec3::new(v * 0.5, -0.3 * u, nz).normalize();
                mesh_vertices.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.32 + u * 0.14, part_id, alpha_scale],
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

    // 4. Reference-Matched Neon Accents & Delicate Internal Skeleton
    let jaw_cyan = [0.04, 0.96, 1.0];
    let cobalt_bright = [0.22, 0.60, 1.0];
    let dorsal_fin_col = [0.32, 0.78, 1.0];
    let spine_col = [0.58, 0.88, 1.0];
    let rib_top = [0.26, 0.72, 1.0];
    let rib_bot = [0.06, 0.44, 0.92];
    let wire_subtle = [0.14, 0.48, 0.92];

    // Dorsal Edge (crisp cobalt, glowing bright on dorsal fin arch) & Hero Turquoise Ventral Jaw
    let contour_steps = 64;
    for s in 0..contour_steps {
        let t0 = (s as f32 / contour_steps as f32) * 0.90;
        let t1 = ((s + 1) as f32 / contour_steps as f32) * 0.90;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        let on_fin = t0 > 0.55 && t0 < 0.70;
        let d_col = if on_fin { dorsal_fin_col } else { cobalt_bright };
        let d_glow = if on_fin { 1.50 } else { 0.72 };
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_top, 0.02),
            Vec3::new(p1.x, p1.y_top, 0.02),
            d_col,
            d_col,
            t0,
            t1,
            0.0,
            d_glow,
        );

        // Hero glowing turquoise-cyan ventral jawline & throat curve (doubled tightly for rich luminous ribbon)
        let jaw_factor = (1.0 - (t0 / 0.52).clamp(0.0, 1.0)).powf(0.70);
        let jaw_factor1 = (1.0 - (t1 / 0.52).clamp(0.0, 1.0)).powf(0.70);
        let v_col0 = lerp_color(cobalt_bright, jaw_cyan, jaw_factor);
        let v_col1 = lerp_color(cobalt_bright, jaw_cyan, jaw_factor1);
        let v_glow = 0.55 + jaw_factor * 1.25;
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_bot, 0.03),
            Vec3::new(p1.x, p1.y_bot, 0.03),
            v_col0,
            v_col1,
            t0,
            t1,
            0.0,
            v_glow,
        );
        if t0 < 0.45 {
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.y_bot + 0.005, 0.03),
                Vec3::new(p1.x, p1.y_bot + 0.005, 0.03),
                v_col0,
                v_col1,
                t0,
                t1,
                0.0,
                v_glow * 0.85,
            );
        }
    }

    // Subtle Mouth Line & Ventral Throat Pleats hugging the luminous cyan jaw
    for g in 0..4 {
        let frac = 0.07 + g as f32 * 0.055;
        for s in 0..18 {
            let t0 = 0.04 + (s as f32 / 18.0) * 0.34;
            let t1 = 0.04 + ((s + 1) as f32 / 18.0) * 0.34;
            let p0 = whale_profile(t0);
            let p1 = whale_profile(t1);
            let y0 = p0.y_bot + (p0.y_top - p0.y_bot) * frac;
            let y1 = p1.y_bot + (p1.y_top - p1.y_bot) * frac;
            let c = lerp_color(jaw_cyan, wire_subtle, g as f32 / 3.0);
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, y0, 0.02),
                Vec3::new(p1.x, y1, 0.02),
                c,
                c,
                t0,
                t1,
                0.0,
                0.52 - g as f32 * 0.08,
            );
        }
    }

    // Delicate Internal Vertebral Spine (ethereal, refined)
    let spine_steps = 48;
    for i in 0..spine_steps {
        let t0 = 0.14 + (i as f32 / spine_steps as f32) * 0.76;
        let t1 = 0.14 + ((i + 1) as f32 / spine_steps as f32) * 0.76;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.spine_y, 0.03),
            Vec3::new(p1.x, p1.spine_y, 0.03),
            spine_col,
            spine_col,
            t0,
            t1,
            0.0,
            0.78,
        );
        if i % 3 == 0 {
            let neural_h = 0.028 * (1.0 - (t0 - 0.14) * 0.72).max(0.18);
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y, 0.03),
                Vec3::new(p0.x - 0.014, p0.spine_y + neural_h, 0.03),
                spine_col,
                rib_top,
                t0,
                t0,
                0.0,
                0.55,
            );
        }
    }

    // 14 Delicate Curved Thoracic Ribs (ghostly cyan-blue internal structure)
    let rib_count = 14;
    for r in 0..rib_count {
        let u = r as f32 / (rib_count - 1) as f32;
        let t = 0.24 + u * 0.34;
        let p = whale_profile(t);
        let depth_scale = (0.56 + 0.44 * (u * PI).sin()).min(1.0);
        let segs = 10;

        let mut prev = Vec3::new(p.x, p.spine_y, 0.03);
        for s in 1..=segs {
            let a = s as f32 / segs as f32;
            let rx = p.x - 0.042 * (a * PI * 0.85).sin() * depth_scale;
            let ry = p.spine_y - (p.spine_y - p.y_bot) * 0.82 * a.powf(0.95) * depth_scale;
            let cur = Vec3::new(rx, ry, 0.03);
            let c0 = lerp_color(rib_top, rib_bot, (s - 1) as f32 / segs as f32);
            let c1 = lerp_color(rib_top, rib_bot, a);
            push_line(
                &mut skeleton_vertices,
                prev,
                cur,
                c0,
                c1,
                t,
                t,
                0.0,
                0.62 * (1.0 - a * 0.34),
            );
            prev = cur;
        }
    }

    // Sleek Upper Rostrum Line & Delicate Glowing Eye Dot
    let mut prev_u = Vec3::new(0.99, 0.005, 0.03);
    for i in 1..=12 {
        let f = i as f32 / 12.0;
        let t = f * 0.25;
        let p = whale_profile(t);
        let cur_u = Vec3::new(p.x, p.y_top * 0.58, 0.03);
        push_line(
            &mut skeleton_vertices,
            prev_u,
            cur_u,
            cobalt_bright,
            wire_subtle,
            t,
            t,
            0.0,
            0.70,
        );
        prev_u = cur_u;
    }

    let eye_center = Vec3::new(0.60, -0.015, 0.05);
    for i in 0..8 {
        let a0 = (i as f32 / 8.0) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / 8.0) * std::f32::consts::TAU;
        push_line(
            &mut skeleton_vertices,
            eye_center + Vec3::new(a0.cos() * 0.011, a0.sin() * 0.008, 0.0),
            eye_center + Vec3::new(a1.cos() * 0.011, a1.sin() * 0.008, 0.0),
            jaw_cyan,
            jaw_cyan,
            0.20,
            0.20,
            0.0,
            1.15,
        );
    }

    // Long Swept Pectoral Flipper Crisp Outlines & Delicate Rays
    for &is_back in &[true, false] {
        let part_id = if is_back { -1.0 } else { 1.0 };
        let g = if is_back { 0.35 } else { 0.95 };
        for &v in &[-1.0_f32, 1.0_f32] {
            let mut prev = fin_2d_point(0.0, v, is_back);
            let is_lead = v > 0.0;
            for i in 1..=12 {
                let u = i as f32 / 12.0;
                let cur = fin_2d_point(u, v, is_back);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    if is_lead && !is_back { jaw_cyan } else { cobalt_bright },
                    cobalt_bright,
                    0.32,
                    0.46,
                    part_id,
                    g * (1.0 - u * 0.32),
                );
                prev = cur;
            }
        }
        if !is_back {
            for ray in 0..3 {
                let v = -0.45 + (ray as f32 / 2.0) * 0.9;
                let mut prev = fin_2d_point(0.0, v * 0.3, false);
                for i in 1..=8 {
                    let u = (i as f32 / 8.0) * 0.85;
                    let cur = fin_2d_point(u, v, false);
                    push_line(
                        &mut skeleton_vertices,
                        prev,
                        cur,
                        rib_top,
                        wire_subtle,
                        0.32,
                        0.46,
                        1.0,
                        0.45,
                    );
                    prev = cur;
                }
            }
        }
    }

    // Arched Crescent Tail Flukes — Bright Electric-Blue Leading Edge (matches reference!)
    for &c in &[1.0_f32, -1.0_f32] {
        let is_lead = c > 0.0;
        let mut prev = fluke_2d_point(-1.0, c);
        for i in 1..=20 {
            let s = -1.0 + 2.0 * (i as f32 / 20.0);
            let cur = fluke_2d_point(s, c);
            push_line(
                &mut skeleton_vertices,
                prev,
                cur,
                if is_lead { dorsal_fin_col } else { wire_subtle },
                cobalt_bright,
                0.92,
                0.96,
                0.0,
                if is_lead { 1.35 } else { 0.42 },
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
