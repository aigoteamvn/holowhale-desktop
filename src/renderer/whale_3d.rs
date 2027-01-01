//! Procedural sleek anatomical 3D whale mesh, delicate holographic skeleton,
//! ribcage, and neon rim geometry for Mode B (plus shared profile curves for Mode A).
//!
//! Styled after an elongated, hydrodynamic humpback/blue whale:
//! - Long flat pointed rostrum with a luminous turquoise-cyan ventral jawline
//! - Slender arched back (~6.5:1 length-to-height ratio) with falcate dorsal fin
//! - Long swept-back pectoral flippers and graceful high-arched crescent flukes
//! - Delicate internal spine & curved ribs visible beneath crisp starfield particles

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// Vertex for translucent holographic whale surface meshes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// `[longitudinal_t, part_id (0=body, +1=right_fin, -1=left_fin), intensity]`
    pub meta: [f32; 3],
}

/// Vertex for neon glowing holographic skeleton, ribs, and wireframe lines.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    /// `[longitudinal_t, part_id, glow_weight]`
    pub meta: [f32; 3],
}

/// Combined GPU geometry bundle for either Mode A or Mode B.
#[derive(Debug, Clone)]
pub struct WhaleGeometry {
    pub mesh_vertices: Vec<MeshVertex>,
    pub mesh_indices: Vec<u32>,
    pub skeleton_vertices: Vec<LineVertex>,
}

/// Parametric anatomical cross-section of a sleek blue/humpback whale at
/// normalized longitudinal coordinate `t` in `[0.0, 1.0]` (`0.0` = pointed snout
/// tip at `x=+1.0`, `1.0` = fluke trailing edge at `x=-1.0`).
#[derive(Debug, Clone, Copy)]
pub struct WhaleCrossSection {
    pub x: f32,
    pub y_top: f32,
    pub y_bot: f32,
    pub z_half: f32,
    pub spine_y: f32,
}

/// Evaluate sleek anatomical whale cross-section at `t` in `[0.0, 1.0]`.
pub fn whale_profile(t: f32) -> WhaleCrossSection {
    let t = t.clamp(0.0, 1.0);
    let x = 1.0 - 2.0 * t;

    // Sleek, gently rising flat rostrum -> gracefully curved dorsal back -> slim peduncle
    let snout_rise = if t < 0.24 {
        (t / 0.24).powf(0.58)
    } else {
        1.0
    };

    // Long slender tail peduncle taper starting after mid-body
    let body_taper = if t <= 0.36 {
        1.0
    } else {
        let u = ((t - 0.36) / 0.56).clamp(0.0, 1.0);
        // Smooth S-taper into a very slender hydrodynamic tail stock
        let s = 1.0 - u * u * (3.0 - 2.0 * u);
        s * 0.88 + 0.12 * (1.0 - u)
    };

    // Subtle upward tail-stock arch near the flukes (gives graceful lift like reference)
    let tail_lift = if t > 0.55 {
        let u = ((t - 0.55) / 0.45).clamp(0.0, 1.0);
        0.068 * u * u
    } else {
        0.0
    };

    // Crisp falcate humpback dorsal hump/fin around t = 0.56..0.68
    let dorsal_fin = if t > 0.56 && t < 0.69 {
        let u = (t - 0.56) / 0.13;
        let f = if u < 0.58 {
            (u / 0.58).powf(1.25)
        } else {
            ((1.0 - u) / 0.42).powf(0.85)
        };
        0.056 * f
    } else {
        0.0
    };

    // Sleek pointed jaw sweeping cleanly into the curved ventral throat pouch (peaks at t~0.30)
    let ventral_curve = if t < 0.32 {
        (t / 0.32 * (PI * 0.5)).sin().powf(0.82)
    } else {
        let u = ((t - 0.32) / 0.60).clamp(0.0, 1.0);
        (1.0 - u).powf(1.45)
    };

    let tail_pinch = if t > 0.88 {
        (1.0 - ((t - 0.88) / 0.12).clamp(0.0, 1.0)).powf(0.55)
    } else {
        1.0
    };

    // Elongated ~6.5:1 proportions: slender dorsal crown + graceful curved throat
    let y_top = (0.095 * snout_rise * body_taper * tail_pinch + tail_lift + dorsal_fin).max(tail_lift + 0.005);
    let y_bot = -(0.148 * ventral_curve * tail_pinch).max(0.005) + tail_lift * 0.85;
    let z_half = (0.125 * snout_rise * body_taper * tail_pinch).max(0.005);

    // Vertebral spine runs smoothly along upper-mid axis
    let spine_y = y_bot * 0.28 + y_top * 0.66;

    WhaleCrossSection {
        x,
        y_top,
        y_bot,
        z_half,
        spine_y,
    }
}

/// Evaluate a point on a long, graceful swept-back humpback pectoral flipper
/// (`side = +1.0` right, `-1.0` left; `u` in `[0, 1]` root->tip, `v` in `[-1, 1]` trailing->leading).
pub fn pectoral_fin_point(u: f32, v: f32, side: f32) -> Vec3 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(-1.0, 1.0);

    // Long slender hydrofoil blade tapering smoothly to a delicate wingtip
    let chord = 0.088 * (1.0 - 0.82 * u.powf(1.25)) * (0.62 + 0.38 * (u * PI).sin());
    let tubercles = if v > 0.5 {
        0.009 * (u * PI * 7.0).sin().max(0.0) * (1.0 - u * 0.5)
    } else {
        0.0
    };

    let sweep_x = 0.42 - 0.46 * u.powf(1.06) + v * (chord + tubercles);
    let sweep_y = -0.105 - 0.24 * u.powf(0.95) - 0.025 * (u * PI).sin();
    let sweep_z = side * (0.11 + 0.38 * u.powf(0.88) + 0.015 * v);

    Vec3::new(sweep_x, sweep_y, sweep_z)
}

/// Evaluate a point on the sculpted horizontal crescent tail flukes
/// (`s` in `[-1, 1]` left->right tip, `c` in `[-1, 1]` trailing->leading chord).
pub fn tail_fluke_point(s: f32, c: f32) -> Vec3 {
    let a = s.abs().clamp(0.0, 1.0);
    let notch = (-(a * a) / 0.032).exp() * 0.052;
    let chord = (0.135 * (1.0 - 0.78 * a.powf(1.40)) - notch * (1.0 - c) * 0.5).max(0.010);
    let sweep_back = 0.17 * a.powf(1.30);

    let x = -0.82 - sweep_back + c * chord * 0.5;
    let y = 0.058 + 0.042 * a * a + 0.010 * c;
    let z = s * 0.36;

    Vec3::new(x, y, z)
}

/// Construct complete Mode B 3D whale mesh, refined 3D holographic skeleton
/// (spine, delicate ribcage, glowing turquoise jaw, cobalt fin/fluke edges), and
/// ethereal wireframe contours.
pub fn build_whale_3d() -> WhaleGeometry {
    let mut mesh_vertices = Vec::with_capacity(4096);
    let mut mesh_indices = Vec::with_capacity(16384);
    let mut skeleton_vertices = Vec::with_capacity(6144);

    // 1. Lofted Sleek 3D Whale Body Mesh
    let rings: usize = 68;
    let segs: usize = 24;
    let body_base = mesh_vertices.len() as u32;

    for r in 0..=rings {
        let t = (r as f32 / rings as f32) * 0.91;
        let prof = whale_profile(t);
        let y_mid = 0.5 * (prof.y_top + prof.y_bot);
        let y_rad = 0.5 * (prof.y_top - prof.y_bot);

        for s in 0..=segs {
            let theta = (s as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();

            let y_local = if st >= 0.0 {
                y_mid + st * y_rad
            } else {
                y_mid + st * y_rad * 1.03
            };
            let z_local = ct * prof.z_half;

            let pos = Vec3::new(prof.x, y_local, z_local);
            let normal = Vec3::new(
                if t < 0.06 { 0.85 } else { 0.06 },
                st / y_rad.max(0.015),
                ct / prof.z_half.max(0.015),
            )
            .normalize_or_zero();

            mesh_vertices.push(MeshVertex {
                position: pos.to_array(),
                normal: normal.to_array(),
                meta: [t, 0.0, 0.95],
            });
        }
    }

    let stride = (segs + 1) as u32;
    for r in 0..rings as u32 {
        for s in 0..segs as u32 {
            let i0 = body_base + r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            mesh_indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }

    // 2. Sculpted 3D Pectoral Flippers & Crescent Tail Flukes
    for &side in &[-1.0_f32, 1.0_f32] {
        add_3d_pectoral_fin(&mut mesh_vertices, &mut mesh_indices, side);
    }
    add_3d_tail_flukes(&mut mesh_vertices, &mut mesh_indices);

    // Palette matching the reference whale:
    // Vivid turquoise-cyan ventral jaw + bright electric cobalt-blue fin/fluke accents + ghostly soft skeleton
    let jaw_cyan = [0.04, 0.95, 1.0];
    let cobalt_bright = [0.24, 0.62, 1.0];
    let spine_col = [0.58, 0.88, 1.0];
    let rib_top = [0.28, 0.72, 1.0];
    let rib_bot = [0.06, 0.44, 0.92];
    let wire_subtle = [0.14, 0.48, 0.92];

    // 3. Hero Luminous Turquoise-Cyan Ventral Jaw & Throat Edge + Cobalt Dorsal Crest
    let contour_steps = 64;
    for s in 0..contour_steps {
        let t0 = (s as f32 / contour_steps as f32) * 0.90;
        let t1 = ((s + 1) as f32 / contour_steps as f32) * 0.90;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        // Dorsal ridge: crisp electric cobalt-blue, brightest over the dorsal fin hump
        let on_dorsal_fin = t0 > 0.55 && t0 < 0.70;
        let dorsal_glow = if on_dorsal_fin { 1.45 } else { 0.72 };
        let dorsal_col = if on_dorsal_fin {
            [0.32, 0.76, 1.0]
        } else {
            cobalt_bright
        };
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_top, 0.0),
            Vec3::new(p1.x, p1.y_top, 0.0),
            dorsal_col,
            dorsal_col,
            t0,
            t1,
            0.0,
            dorsal_glow,
        );

        // Ventral jawline & throat: hero brilliant turquoise-cyan glow from nose to belly!
        let jaw_factor = (1.0 - (t0 / 0.52).clamp(0.0, 1.0)).powf(0.75);
        let v_col0 = lerp_color(cobalt_bright, jaw_cyan, jaw_factor);
        let v_col1 = lerp_color(cobalt_bright, jaw_cyan, (1.0 - (t1 / 0.52).clamp(0.0, 1.0)).powf(0.75));
        let v_glow = 0.55 + jaw_factor * 1.15;
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.y_bot, 0.0),
            Vec3::new(p1.x, p1.y_bot, 0.0),
            v_col0,
            v_col1,
            t0,
            t1,
            0.0,
            v_glow,
        );
        // Subtle twin lateral cyan throat highlight lines hugging the lower jaw
        if t0 < 0.46 {
            for &side in &[-1.0_f32, 1.0_f32] {
                let z0 = side * p0.z_half * 0.48;
                let z1 = side * p1.z_half * 0.48;
                push_line(
                    &mut skeleton_vertices,
                    Vec3::new(p0.x, p0.y_bot * 0.88, z0),
                    Vec3::new(p1.x, p1.y_bot * 0.88, z1),
                    v_col0,
                    v_col1,
                    t0,
                    t1,
                    0.0,
                    v_glow * 0.65,
                );
            }
        }
    }

    // 4. Delicate Internal 3D Vertebral Spine (ethereal, doesn't overpower starfield)
    let spine_steps = 52;
    for i in 0..spine_steps {
        let t0 = 0.14 + (i as f32 / spine_steps as f32) * 0.76;
        let t1 = 0.14 + ((i + 1) as f32 / spine_steps as f32) * 0.76;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        push_line(
            &mut skeleton_vertices,
            Vec3::new(p0.x, p0.spine_y, 0.0),
            Vec3::new(p1.x, p1.spine_y, 0.0),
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
                Vec3::new(p0.x, p0.spine_y, 0.0),
                Vec3::new(p0.x - 0.014, p0.spine_y + neural_h, 0.0),
                spine_col,
                rib_top,
                t0,
                t0,
                0.0,
                0.55,
            );
        }
    }

    // 5. Delicate 3D Articulated Ribcage (14 pairs of thin curved thoracic ribs)
    let rib_count = 14;
    for r in 0..rib_count {
        let u = r as f32 / (rib_count - 1) as f32;
        let t = 0.24 + u * 0.34;
        let prof = whale_profile(t);
        let rib_depth_scale = (0.55 + 0.45 * (u * PI).sin()).min(1.0);
        let rib_segs = 12;

        for &side in &[-1.0_f32, 1.0_f32] {
            let mut prev = Vec3::new(prof.x, prof.spine_y, 0.0);
            for s in 1..=rib_segs {
                let a = s as f32 / rib_segs as f32;
                let ang = a * PI * 0.86;
                let rx = prof.x - 0.036 * a.powf(1.2) * rib_depth_scale;
                let ry = prof.spine_y
                    - (prof.spine_y - prof.y_bot) * 0.84 * (0.5 - 0.5 * ang.cos()) * rib_depth_scale;
                let rz = side * prof.z_half * 0.82 * ang.sin() * (0.85 + 0.15 * rib_depth_scale);
                let cur = Vec3::new(rx, ry, rz);

                let c0 = lerp_color(rib_top, rib_bot, (s - 1) as f32 / rib_segs as f32);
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
                    0.62 * (1.0 - a * 0.35),
                );
                prev = cur;
            }
        }
    }

    // 6. Sleek Skull & Pointed Upper/Lower Jaw Lines
    for &side in &[-1.0_f32, 1.0_f32] {
        let mut prev_u = Vec3::new(0.995, 0.005, 0.0);
        let mut prev_l = Vec3::new(0.985, -0.005, 0.0);
        for i in 1..=12 {
            let f = i as f32 / 12.0;
            let t = f * 0.26;
            let p = whale_profile(t);
            let cur_u = Vec3::new(p.x, p.y_top * 0.72, side * p.z_half * 0.78 * f.powf(0.75));
            let cur_l = Vec3::new(p.x, p.y_bot * 0.88, side * p.z_half * 0.76 * f.powf(0.75));
            push_line(
                &mut skeleton_vertices,
                prev_u,
                cur_u,
                cobalt_bright,
                wire_subtle,
                t,
                t,
                0.0,
                0.72,
            );
            push_line(
                &mut skeleton_vertices,
                prev_l,
                cur_l,
                jaw_cyan,
                cobalt_bright,
                t,
                t,
                0.0,
                1.05,
            );
            prev_u = cur_u;
            prev_l = cur_l;
        }
    }

    // 7. Pectoral Flipper Crisp Edges & Subtle Bone Rays
    for &side in &[-1.0_f32, 1.0_f32] {
        for &v in &[-1.0_f32, 1.0_f32] {
            let mut prev = pectoral_fin_point(0.0, v, side);
            let is_lead = v > 0.0;
            for i in 1..=14 {
                let u = i as f32 / 14.0;
                let cur = pectoral_fin_point(u, v, side);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    if is_lead { jaw_cyan } else { cobalt_bright },
                    cobalt_bright,
                    0.32,
                    0.46,
                    side,
                    if is_lead { 1.05 } else { 0.62 } * (1.0 - u * 0.28),
                );
                prev = cur;
            }
        }
        for ray in 0..3 {
            let v = -0.45 + (ray as f32 / 2.0) * 0.9;
            let mut prev = pectoral_fin_point(0.0, v * 0.3, side);
            for i in 1..=8 {
                let u = (i as f32 / 8.0) * 0.85;
                let cur = pectoral_fin_point(u, v, side);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    rib_top,
                    wire_subtle,
                    0.32,
                    0.46,
                    side,
                    0.45,
                );
                prev = cur;
            }
        }
    }

    // 8. Tail Flukes Crisp Electric-Blue Leading Edge
    for &c in &[1.0_f32, -1.0_f32] {
        let is_lead = c > 0.0;
        let mut prev = tail_fluke_point(-1.0, c);
        for i in 1..=24 {
            let s = -1.0 + (i as f32 / 24.0) * 2.0;
            let cur = tail_fluke_point(s, c);
            push_line(
                &mut skeleton_vertices,
                prev,
                cur,
                if is_lead { [0.30, 0.72, 1.0] } else { wire_subtle },
                cobalt_bright,
                0.92,
                0.96,
                0.0,
                if is_lead { 1.25 } else { 0.45 },
            );
            prev = cur;
        }
    }

    // 9. Whisper-Thin Longitudinal Streamlines (keeps 3D volume readable without grid clutter)
    for l in 0..6 {
        let theta = (l as f32 / 6.0) * TAU;
        let ct = theta.cos();
        let st = theta.sin();
        let mut prev: Option<(Vec3, f32)> = None;
        for r in 0..=36 {
            let t = (r as f32 / 36.0) * 0.90;
            let p = whale_profile(t);
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let cur = Vec3::new(p.x, y_mid + st * y_rad, ct * p.z_half);
            if let Some((pv, pt)) = prev {
                push_line(
                    &mut skeleton_vertices,
                    pv,
                    cur,
                    wire_subtle,
                    wire_subtle,
                    pt,
                    t,
                    0.0,
                    0.26,
                );
            }
            prev = Some((cur, t));
        }
    }

    WhaleGeometry {
        mesh_vertices,
        mesh_indices,
        skeleton_vertices,
    }
}

fn add_3d_pectoral_fin(verts: &mut Vec<MeshVertex>, indices: &mut Vec<u32>, side: f32) {
    let u_steps: usize = 16;
    let v_steps: usize = 6;

    for &face in &[-1.0_f32, 1.0_f32] {
        let face_base = verts.len() as u32;
        for iu in 0..=u_steps {
            let u = iu as f32 / u_steps as f32;
            for iv in 0..=v_steps {
                let v = -1.0 + 2.0 * (iv as f32 / v_steps as f32);
                let center = pectoral_fin_point(u, v, side);
                let thick = 0.012 * (1.0 - v * v).max(0.0).sqrt() * (1.0 - 0.72 * u);
                let pos = center + Vec3::new(0.0, face * thick, 0.0);
                let normal = Vec3::new(0.0, face, side * 0.35).normalize();
                verts.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.32 + u * 0.14, side, 0.85],
                });
            }
        }
        let stride = (v_steps + 1) as u32;
        for iu in 0..u_steps as u32 {
            for iv in 0..v_steps as u32 {
                let i0 = face_base + iu * stride + iv;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                if face > 0.0 {
                    indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
                } else {
                    indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
                }
            }
        }
    }
}

fn add_3d_tail_flukes(verts: &mut Vec<MeshVertex>, indices: &mut Vec<u32>) {
    let s_steps: usize = 24;
    let c_steps: usize = 6;

    for &face in &[-1.0_f32, 1.0_f32] {
        let face_base = verts.len() as u32;
        for is in 0..=s_steps {
            let s = -1.0 + 2.0 * (is as f32 / s_steps as f32);
            for ic in 0..=c_steps {
                let c = -1.0 + 2.0 * (ic as f32 / c_steps as f32);
                let center = tail_fluke_point(s, c);
                let thick = 0.011 * (1.0 - c * c).max(0.0).sqrt() * (1.0 - 0.65 * s.abs());
                let pos = center + Vec3::new(0.0, face * thick, 0.0);
                let normal = Vec3::new(0.0, face, 0.0);
                verts.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.92, 0.0, 0.90],
                });
            }
        }
        let stride = (c_steps + 1) as u32;
        for is in 0..s_steps as u32 {
            for ic in 0..c_steps as u32 {
                let i0 = face_base + is * stride + ic;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                if face > 0.0 {
                    indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
                } else {
                    indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn push_line(
    out: &mut Vec<LineVertex>,
    a: Vec3,
    b: Vec3,
    ca: [f32; 3],
    cb: [f32; 3],
    ta: f32,
    tb: f32,
    part_id: f32,
    glow: f32,
) {
    out.push(LineVertex {
        position: a.to_array(),
        color: ca,
        meta: [ta, part_id, glow],
    });
    out.push(LineVertex {
        position: b.to_array(),
        color: cb,
        meta: [tb, part_id, glow],
    });
}

pub fn lerp_color(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
