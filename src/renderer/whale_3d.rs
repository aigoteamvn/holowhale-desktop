//! Procedural anatomical 3D whale mesh, holographic skeleton, ribcage, and
//! neon wireframe geometry for Mode B (also supplies shared anatomical profile
//! equations for Mode A and particle sampling).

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

/// Parametric anatomical cross-section of a humpback/blue whale at normalized
/// longitudinal coordinate `t` in `[0.0, 1.0]` (`0.0` = snout tip at `x=+1.0`,
/// `1.0` = fluke trailing tip at `x=-1.0`).
#[derive(Debug, Clone, Copy)]
pub struct WhaleCrossSection {
    pub x: f32,
    pub y_top: f32,
    pub y_bot: f32,
    pub z_half: f32,
    pub spine_y: f32,
}

/// Evaluate anatomical whale cross-section at `t` in `[0.0, 1.0]`.
pub fn whale_profile(t: f32) -> WhaleCrossSection {
    let t = t.clamp(0.0, 1.0);
    let x = 1.0 - 2.0 * t;

    // Smooth snout dome (t: 0..0.14)
    let snout_cap = if t < 0.14 {
        (t / 0.14 * (PI * 0.5)).sin().powf(0.62)
    } else {
        1.0
    };

    // Tail peduncle taper (t: 0.34..0.90)
    let body_taper = if t <= 0.32 {
        1.0
    } else {
        let u = ((t - 0.32) / 0.58).clamp(0.0, 1.0);
        // Smooth graceful taper into narrow caudal peduncle
        (1.0 - u * u * (3.0 - 2.0 * u)) * 0.86 + 0.14 * (1.0 - u)
    };

    // Subtle organic dorsal arch + rostrum dip
    let dorsal_arch = 0.045 * (t * PI * 1.15).sin() - 0.025 * (1.0 - t).powf(2.4);

    // Distinctive swept humpback dorsal fin around t = 0.65..0.74
    let dorsal_fin = if t > 0.62 && t < 0.75 {
        let u = (t - 0.62) / 0.13;
        // Asymmetric falcate fin (gentler rise, sharper swept trailing edge)
        let f = if u < 0.65 {
            (u / 0.65).powf(1.3)
        } else {
            ((1.0 - u) / 0.35).powf(0.75)
        };
        0.072 * f
    } else {
        0.0
    };

    // Broad ventral throat pouch (whale pleats) peaking around t = 0.22..0.38
    let throat_bulge = (-(t - 0.27).powi(2) / 0.028).exp() * 0.085;

    // Slight graceful tail stock narrowing right before flukes (t > 0.88)
    let tail_pinch = if t > 0.86 {
        (1.0 - ((t - 0.86) / 0.14).clamp(0.0, 1.0)).powf(0.55)
    } else {
        1.0
    };

    let y_top = (0.175 * snout_cap * body_taper * tail_pinch + dorsal_arch + dorsal_fin).max(0.008);
    let y_bot = -(0.165 * snout_cap * body_taper * tail_pinch + throat_bulge).max(0.008);
    let z_half = (0.195 * snout_cap * body_taper * tail_pinch).max(0.006);

    // Vertebral spine runs slightly dorsal of geometric center
    let spine_y = y_bot * 0.22 + y_top * 0.62;

    WhaleCrossSection {
        x,
        y_top,
        y_bot,
        z_half,
        spine_y,
    }
}

/// Evaluate a point on a graceful swept pectoral flipper (`side = +1.0` right,
/// `-1.0` left) for `u` in `[0, 1]` (root -> tip) and `v` in `[-1, 1]` (trailing -> leading).
pub fn pectoral_fin_point(u: f32, v: f32, side: f32) -> Vec3 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(-1.0, 1.0);

    // Root attaches on lower-lateral thorax around x = +0.34, y = -0.10, z = side * 0.16
    let chord = 0.12 * (1.0 - 0.78 * u.powf(1.35)) * (0.65 + 0.35 * (u * PI).sin());
    // Scalloped humpback leading-edge tubercles
    let tubercles = if v > 0.5 {
        0.012 * (u * PI * 7.0).sin().max(0.0) * (1.0 - u * 0.5)
    } else {
        0.0
    };

    let sweep_x = 0.34 - 0.54 * u.powf(1.08) + v * (chord + tubercles);
    let sweep_y = -0.09 - 0.16 * u.powf(0.95) - 0.03 * (u * PI).sin();
    let sweep_z = side * (0.165 + 0.44 * u.powf(0.88) + 0.02 * v);

    Vec3::new(sweep_x, sweep_y, sweep_z)
}

/// Evaluate a point on the horizontal crescent tail flukes (`s` in `[-1, 1]` left->right tip,
/// `c` in `[-1, 1]` trailing -> leading chord).
pub fn tail_fluke_point(s: f32, c: f32) -> Vec3 {
    let a = s.abs().clamp(0.0, 1.0);
    // Broad crescent sweep with central fluke notch
    let notch = (-(a * a) / 0.035).exp() * 0.065;
    let chord = (0.155 * (1.0 - 0.75 * a.powf(1.45)) - notch * (1.0 - c) * 0.5).max(0.012);
    let sweep_back = 0.18 * a.powf(1.35);

    let x = -0.78 - sweep_back + c * chord * 0.5;
    // Slight natural graceful dihedral
    let y = 0.012 * a * a + 0.008 * c;
    let z = s * 0.42;

    Vec3::new(x, y, z)
}

/// Construct complete Mode B 3D whale mesh, 3D holographic skeleton (spine,
/// 16 rib pairs, skull/jaw, flipper rays), and neon cyan wireframe.
pub fn build_whale_3d() -> WhaleGeometry {
    let mut mesh_vertices = Vec::with_capacity(4096);
    let mut mesh_indices = Vec::with_capacity(16384);
    let mut skeleton_vertices = Vec::with_capacity(8192);

    // 1. Lofted 3D Whale Body Mesh (snout to caudal peduncle)
    let rings: usize = 64;
    let segs: usize = 24;
    let body_base = mesh_vertices.len() as u32;

    for r in 0..=rings {
        let t = (r as f32 / rings as f32) * 0.90;
        let prof = whale_profile(t);
        let y_mid = 0.5 * (prof.y_top + prof.y_bot);
        let y_rad = 0.5 * (prof.y_top - prof.y_bot);

        for s in 0..=segs {
            let theta = (s as f32 / segs as f32) * TAU;
            let ct = theta.cos();
            let st = theta.sin();

            // Subtle flatter dorsal back & fuller ventral throat shape
            let y_local = if st >= 0.0 {
                y_mid + st * y_rad
            } else {
                y_mid + st * y_rad * 1.04
            };
            // Subtle ventral throat groove ridges on head/belly
            let pleat = if st < -0.25 && t > 0.08 && t < 0.46 {
                0.005 * (ct * 14.0).sin() * (-st)
            } else {
                0.0
            };
            let z_local = ct * (prof.z_half + pleat);

            let pos = Vec3::new(prof.x, y_local, z_local);
            let normal = Vec3::new(
                if t < 0.05 { 0.85 } else { 0.08 },
                st / y_rad.max(0.02),
                ct / prof.z_half.max(0.02),
            )
            .normalize_or_zero();

            mesh_vertices.push(MeshVertex {
                position: pos.to_array(),
                normal: normal.to_array(),
                meta: [t, 0.0, 1.0],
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

    // 2. Sculpted 3D Pectoral Flippers (Left & Right)
    for &side in &[-1.0_f32, 1.0_f32] {
        add_3d_pectoral_fin(&mut mesh_vertices, &mut mesh_indices, side);
    }

    // 3. Sculpted 3D Crescent Tail Flukes
    add_3d_tail_flukes(&mut mesh_vertices, &mut mesh_indices);

    // 4. 3D Holographic Skeleton: Vertebral Spine + Processes
    let spine_col = [0.76, 0.98, 1.0];
    let rib_col_top = [0.42, 0.95, 1.0];
    let rib_col_bot = [0.08, 0.62, 1.0];
    let wire_col = [0.06, 0.78, 1.0];
    let skull_col = [0.65, 0.96, 1.0];

    let spine_steps = 56;
    for i in 0..spine_steps {
        let t0 = 0.14 + (i as f32 / spine_steps as f32) * 0.76;
        let t1 = 0.14 + ((i + 1) as f32 / spine_steps as f32) * 0.76;
        let p0 = whale_profile(t0);
        let p1 = whale_profile(t1);

        // Main vertebral column (doubled slightly vertically for crisp visual thickness)
        for &dy in &[-0.004_f32, 0.004_f32] {
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y + dy, 0.0),
                Vec3::new(p1.x, p1.spine_y + dy, 0.0),
                spine_col,
                spine_col,
                t0,
                t1,
                0.0,
                1.35,
            );
        }

        // Dorsal neural spines & ventral chevrons (iconic whale skeleton silhouette)
        if i % 2 == 0 {
            let neural_h = 0.042 * (1.0 - (t0 - 0.14) * 0.72).max(0.18);
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y, 0.0),
                Vec3::new(p0.x - 0.016, p0.spine_y + neural_h, 0.0),
                spine_col,
                rib_col_top,
                t0,
                t0,
                0.0,
                1.05,
            );
            // Transverse processes along lumbar/caudal spine
            let trans_w = p0.z_half * 0.42;
            push_line(
                &mut skeleton_vertices,
                Vec3::new(p0.x, p0.spine_y, -trans_w),
                Vec3::new(p0.x, p0.spine_y, trans_w),
                rib_col_bot,
                rib_col_bot,
                t0,
                t0,
                0.0,
                0.75,
            );
        }
    }

    // 5. 3D Articulated Ribcage (16 pairs of curved thoracic ribs!)
    let rib_count = 16;
    for r in 0..rib_count {
        let u = r as f32 / (rib_count - 1) as f32;
        let t = 0.25 + u * 0.34; // Ribcage spans t = 0.25..0.59
        let prof = whale_profile(t);
        let rib_depth_scale = (0.55 + 0.45 * (u * PI).sin()).min(1.0);
        let rib_segs = 14;

        for &side in &[-1.0_f32, 1.0_f32] {
            let mut prev = Vec3::new(prof.x, prof.spine_y, 0.0);
            for s in 1..=rib_segs {
                let a = s as f32 / rib_segs as f32; // 0 = spine, 1 = ventral tip
                let ang = a * PI * 0.88;
                // Ribs sweep slightly backward as they wrap ventrally around thoracic cavity
                let rx = prof.x - 0.042 * a.powf(1.25) * rib_depth_scale;
                let ry = prof.spine_y
                    - (prof.spine_y - prof.y_bot) * 0.88 * (0.5 - 0.5 * ang.cos()) * rib_depth_scale;
                let rz = side * prof.z_half * 0.84 * ang.sin() * (0.85 + 0.15 * rib_depth_scale);
                let cur = Vec3::new(rx, ry, rz);

                let c0 = lerp_color(rib_col_top, rib_col_bot, (s - 1) as f32 / rib_segs as f32);
                let c1 = lerp_color(rib_col_top, rib_col_bot, a);
                let glow = 1.25 * (1.0 - a * 0.32);

                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    c0,
                    c1,
                    t,
                    t,
                    0.0,
                    glow,
                );
                prev = cur;
            }
        }
    }

    // 6. 3D Anatomical Skull, Upper Rostrum & Mandible (Lower Jaw)
    let skull_steps = 12;
    for &side in &[-1.0_f32, 1.0_f32] {
        // Upper rostrum arch (maxilla)
        let mut prev_u = Vec3::new(0.99, 0.01, 0.0);
        // Lower mandible arch
        let mut prev_l = Vec3::new(0.97, -0.02, 0.0);
        for i in 1..=skull_steps {
            let f = i as f32 / skull_steps as f32;
            let t = f * 0.25;
            let p = whale_profile(t);
            let cur_u = Vec3::new(p.x, p.y_top * 0.72, side * p.z_half * 0.76 * f.powf(0.75));
            let cur_l = Vec3::new(p.x, p.y_bot * 0.76, side * p.z_half * 0.82 * f.powf(0.72));

            push_line(
                &mut skeleton_vertices,
                prev_u,
                cur_u,
                skull_col,
                skull_col,
                t,
                t,
                0.0,
                1.25,
            );
            push_line(
                &mut skeleton_vertices,
                prev_l,
                cur_l,
                rib_col_top,
                rib_col_bot,
                t,
                t,
                0.0,
                1.10,
            );

            // Subtle vertical baleen/jaw struts
            if i % 3 == 0 {
                push_line(
                    &mut skeleton_vertices,
                    cur_u,
                    cur_l,
                    wire_col,
                    rib_col_bot,
                    t,
                    t,
                    0.0,
                    0.65,
                );
            }
            prev_u = cur_u;
            prev_l = cur_l;
        }
        // Cranial dome ring connecting jaw hinge back to cervical spine
        let p_hinge = whale_profile(0.24);
        let p_neck = whale_profile(0.16);
        push_line(
            &mut skeleton_vertices,
            Vec3::new(p_hinge.x, p_hinge.y_bot * 0.72, side * p_hinge.z_half * 0.78),
            Vec3::new(p_neck.x, p_neck.spine_y, 0.0),
            skull_col,
            spine_col,
            0.24,
            0.16,
            0.0,
            1.15,
        );
    }

    // 7. 3D Pectoral Flipper Bone Rays & Wireframe Outlines
    for &side in &[-1.0_f32, 1.0_f32] {
        // Leading and trailing edges
        for &v in &[-1.0_f32, 1.0_f32] {
            let mut prev = pectoral_fin_point(0.0, v, side);
            for i in 1..=14 {
                let u = i as f32 / 14.0;
                let cur = pectoral_fin_point(u, v, side);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    rib_col_top,
                    wire_col,
                    0.34,
                    0.45,
                    side,
                    1.05,
                );
                prev = cur;
            }
        }
        // 4 internal phalange bone rays
        for ray in 0..4 {
            let v = -0.65 + (ray as f32 / 3.0) * 1.3;
            let max_u = 0.72 + 0.25 * (1.0 - (v.abs() * 0.5));
            let mut prev = pectoral_fin_point(0.0, v * 0.4, side);
            for i in 1..=10 {
                let u = (i as f32 / 10.0) * max_u;
                let cur = pectoral_fin_point(u, v, side);
                push_line(
                    &mut skeleton_vertices,
                    prev,
                    cur,
                    skull_col,
                    rib_col_top,
                    0.34,
                    0.45,
                    side,
                    0.95,
                );
                prev = cur;
            }
        }
    }

    // 8. 3D Tail Fluke Wireframe & Structural Rays
    for &c in &[-1.0_f32, 1.0_f32] {
        let mut prev = tail_fluke_point(-1.0, c);
        for i in 1..=24 {
            let s = -1.0 + (i as f32 / 24.0) * 2.0;
            let cur = tail_fluke_point(s, c);
            push_line(
                &mut skeleton_vertices,
                prev,
                cur,
                rib_col_top,
                wire_col,
                0.92,
                0.95,
                0.0,
                1.05,
            );
            prev = cur;
        }
    }
    for i in -5..=5 {
        let s = i as f32 / 5.0;
        let a = tail_fluke_point(s * 0.25, 0.9);
        let b = tail_fluke_point(s, -0.95);
        push_line(
            &mut skeleton_vertices,
            a,
            b,
            wire_col,
            rib_col_bot,
            0.88,
            0.98,
            0.0,
            0.70,
        );
    }

    // 9. Neon Holographic Wireframe Longitudinal Streamlines & Cross-Section Rings
    let wire_longitudes = 8;
    for l in 0..wire_longitudes {
        let theta = (l as f32 / wire_longitudes as f32) * TAU;
        let ct = theta.cos();
        let st = theta.sin();
        let mut prev: Option<(Vec3, f32)> = None;
        for r in 0..=40 {
            let t = (r as f32 / 40.0) * 0.89;
            let p = whale_profile(t);
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let cur = Vec3::new(p.x, y_mid + st * y_rad, ct * p.z_half);
            if let Some((pv, pt)) = prev {
                push_line(
                    &mut skeleton_vertices,
                    pv,
                    cur,
                    wire_col,
                    wire_col,
                    pt,
                    t,
                    0.0,
                    0.52,
                );
            }
            prev = Some((cur, t));
        }
    }

    for r in 1..15 {
        let t = (r as f32 / 15.0) * 0.86;
        let p = whale_profile(t);
        let y_mid = 0.5 * (p.y_top + p.y_bot);
        let y_rad = 0.5 * (p.y_top - p.y_bot);
        let ring_segs = 20;
        for s in 0..ring_segs {
            let a0 = (s as f32 / ring_segs as f32) * TAU;
            let a1 = ((s + 1) as f32 / ring_segs as f32) * TAU;
            let p0 = Vec3::new(p.x, y_mid + a0.sin() * y_rad, a0.cos() * p.z_half);
            let p1 = Vec3::new(p.x, y_mid + a1.sin() * y_rad, a1.cos() * p.z_half);
            push_line(
                &mut skeleton_vertices,
                p0,
                p1,
                wire_col,
                rib_col_bot,
                t,
                t,
                0.0,
                0.38,
            );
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
    let base = verts.len() as u32;

    // Two-sided thin airfoil fin
    for &face in &[-1.0_f32, 1.0_f32] {
        let face_base = verts.len() as u32;
        for iu in 0..=u_steps {
            let u = iu as f32 / u_steps as f32;
            for iv in 0..=v_steps {
                let v = -1.0 + 2.0 * (iv as f32 / v_steps as f32);
                let center = pectoral_fin_point(u, v, side);
                let thick = 0.015 * (1.0 - v * v).max(0.0).sqrt() * (1.0 - 0.72 * u);
                let pos = center + Vec3::new(0.0, face * thick, 0.0);
                let normal = Vec3::new(0.0, face, side * 0.35).normalize();
                verts.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.34 + u * 0.14, side, 0.90],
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
    let _ = base;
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
                let thick = 0.014 * (1.0 - c * c).max(0.0).sqrt() * (1.0 - 0.65 * s.abs());
                let pos = center + Vec3::new(0.0, face * thick, 0.0);
                let normal = Vec3::new(0.0, face, 0.0);
                verts.push(MeshVertex {
                    position: pos.to_array(),
                    normal: normal.to_array(),
                    meta: [0.92, 0.0, 0.95],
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
