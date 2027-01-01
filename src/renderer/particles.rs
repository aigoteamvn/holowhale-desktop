//! Reusable GPU-instanced bioluminescent particle engine.
//!
//! Generates thousands of luminous particles with full physical & visual
//! attributes (`position`, `velocity`, `lifetime`, `size`, `opacity`, `color`,
//! `glow_intensity`, `phase`) uploaded once per preset and animated completely
//! on the GPU via `particles.wgsl`.

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};

use crate::animation::physics::{sample_biolum_color, FastRng};
use crate::renderer::whale_2d::{fin_2d_point, fluke_2d_point};
use crate::renderer::whale_3d::{pectoral_fin_point, tail_fluke_point, whale_profile};
use crate::settings::ParticleDensity;

/// Billboard corner vertex for GPU instancing.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct QuadVertex {
    pub corner: [f32; 2],
}

pub const PARTICLE_QUAD_VERTICES: [QuadVertex; 4] = [
    QuadVertex { corner: [-1.0, -1.0] },
    QuadVertex { corner: [1.0, -1.0] },
    QuadVertex { corner: [1.0, 1.0] },
    QuadVertex { corner: [-1.0, 1.0] },
];

pub const PARTICLE_QUAD_INDICES: [u16; 6] = [0, 1, 2, 0, 2, 3];

/// Per-instance GPU particle descriptor carrying all requested particle
/// properties (`position`, `velocity`, `lifetime`, `size`, `opacity`, `color`,
/// `glow_intensity`, `phase`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ParticleInstance {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub color: [f32; 3],
    /// `[lifetime, size, opacity, glow_intensity]`
    pub props: [f32; 4],
    /// `[phase, kind (0=surface, 1=trail, 2=ambient), part_id, longitudinal_t]`
    pub meta: [f32; 4],
}

/// Generate Mode A (2D side-view) luminous particle cloud, wake trails, and
/// ambient floating stardust for the selected density preset.
pub fn build_particles_2d(density: ParticleDensity) -> Vec<ParticleInstance> {
    let total = density.particle_count();
    let surface_n = (total * 56) / 100;
    let trail_n = (total * 34) / 100;
    let ambient_n = total.saturating_sub(surface_n + trail_n);

    let mut out = Vec::with_capacity(total);
    let mut rng = FastRng::new(0x484F_4C4F_5748_414C);

    // 1. Body, Skeleton, Flipper & Fluke Surface Particles (kind = 0.0)
    for i in 0..surface_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t, is_highlight) = if pick < 0.72 {
            // Whale body & ribcage surface (concentrated along dorsal/ventral glowing edges)
            let t = rng.next_f32().powf(0.88) * 0.90;
            let p = whale_profile(t);
            let edge_bias = if rng.next_f32() < 0.48 {
                let sgn = if rng.next_f32() < 0.55 { 1.0 } else { -1.0 };
                sgn * (0.72 + 0.28 * rng.next_f32())
            } else {
                rng.range(-1.0, 1.0)
            };
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let y = y_mid + edge_bias * y_rad;
            let z = rng.range(-0.04, 0.07);
            let hi = edge_bias.abs() > 0.85 || (y - p.spine_y).abs() < 0.025;
            (
                [p.x, y, z],
                [rng.range(-0.4, 0.4), edge_bias, rng.range(-0.3, 0.3)],
                0.0,
                t,
                hi,
            )
        } else if pick < 0.87 {
            // Pectoral flipper bioluminescent particles
            let is_back = rng.next_f32() < 0.28;
            let u = rng.next_f32();
            let v = if rng.next_f32() < 0.5 {
                (if rng.next_f32() < 0.5 { 1.0 } else { -1.0 }) * rng.range(0.7, 1.0)
            } else {
                rng.range(-1.0, 1.0)
            };
            let pt = fin_2d_point(u, v, is_back);
            (
                pt.to_array(),
                [rng.range(-0.3, 0.3), rng.range(-0.4, 0.4), 0.2],
                if is_back { -1.0 } else { 1.0 },
                0.35 + u * 0.12,
                u > 0.72 || v.abs() > 0.85,
            )
        } else {
            // Tail flukes glowing particles
            let s = rng.range(-1.0, 1.0);
            let c = rng.range(-1.0, 1.0);
            let pt = fluke_2d_point(s, c);
            (
                pt.to_array(),
                [rng.range(-0.3, 0.3), s * 0.5, 0.1],
                0.0,
                0.92,
                s.abs() > 0.70 || c.abs() > 0.75,
            )
        };

        let color = sample_biolum_color(&mut rng, is_highlight && (i % 3 == 0));
        let size = if is_highlight {
            rng.range(0.007, 0.015)
        } else {
            rng.range(0.004, 0.010)
        };

        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color,
            props: [
                rng.range(1.6, 3.6),
                size,
                rng.range(0.32, 0.75),
                if is_highlight { rng.range(1.1, 1.8) } else { rng.range(0.55, 1.05) },
            ],
            meta: [rng.next_f32(), 0.0, part_id, t],
        });
    }

    // 2. Streaming Wake, Fin-Tip & Dorsal Trails (kind = 1.0)
    for _ in 0..trail_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t) = if pick < 0.52 {
            // Tail fluke trailing wake stream
            let s = rng.range(-1.0, 1.0);
            let pt = fluke_2d_point(s, rng.range(-1.0, -0.35));
            (
                pt.to_array(),
                [-1.0, s * rng.range(0.05, 0.45), rng.range(-0.1, 0.1)],
                0.0,
                0.95,
            )
        } else if pick < 0.78 {
            // Pectoral flipper trailing silk stream
            let u = rng.range(0.35, 1.0);
            let pt = fin_2d_point(u, rng.range(-1.0, -0.5), false);
            (
                pt.to_array(),
                [-0.85, rng.range(-0.25, 0.25), rng.range(-0.1, 0.1)],
                1.0,
                0.42,
            )
        } else {
            // Dorsal & body streamline shedding particles
            let t = rng.range(0.18, 0.85);
            let p = whale_profile(t);
            let top = rng.next_f32() < 0.62;
            let y = if top { p.y_top } else { p.y_bot };
            (
                [p.x, y, rng.range(-0.02, 0.04)],
                [-0.75, if top { rng.range(0.02, 0.25) } else { rng.range(-0.25, -0.02) }, 0.0],
                0.0,
                t,
            )
        };

        let is_hi = rng.next_f32() < 0.18;
        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color: sample_biolum_color(&mut rng, is_hi),
            props: [
                rng.range(1.4, 3.4),
                rng.range(0.005, 0.014),
                rng.range(0.35, 0.80),
                rng.range(0.9, 1.65),
            ],
            meta: [rng.next_f32(), 1.0, part_id, t],
        });
    }

    // 3. Subtle Floating Bioluminescent Aura Stardust (kind = 2.0)
    for _ in 0..ambient_n {
        let pos = [
            rng.range(-2.4, 1.5),
            rng.range(-0.85, 0.85),
            rng.range(-0.15, 0.15),
        ];
        let is_hi = rng.next_f32() < 0.15;
        out.push(ParticleInstance {
            position: pos,
            velocity: [rng.range(-0.2, 0.2), rng.range(-0.2, 0.2), 0.0],
            color: sample_biolum_color(&mut rng, is_hi),
            props: [
                rng.range(2.5, 5.5),
                rng.range(0.006, 0.016),
                rng.range(0.22, 0.58),
                rng.range(0.8, 1.5),
            ],
            meta: [rng.next_f32(), 2.0, 0.0, 0.5],
        });
    }

    out
}

/// Generate Mode B (3D volumetric) luminous surface particles, 3D wake trails,
/// and 3D ambient floating stardust for the selected density preset.
pub fn build_particles_3d(density: ParticleDensity) -> Vec<ParticleInstance> {
    let total = density.particle_count();
    let surface_n = (total * 58) / 100;
    let trail_n = (total * 32) / 100;
    let ambient_n = total.saturating_sub(surface_n + trail_n);

    let mut out = Vec::with_capacity(total);
    let mut rng = FastRng::new(0x3344_5748_414C_4533);

    // 1. 3D Volumetric Body, Ribs, Flippers & Flukes Surface Particles (kind = 0.0)
    for i in 0..surface_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t, is_highlight) = if pick < 0.68 {
            let t = rng.next_f32().powf(0.90) * 0.90;
            let p = whale_profile(t);
            let theta = rng.range(0.0, TAU);
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            // Place most particles right on the holographic skin shell, plus a soft ribcage cluster
            let radial = if rng.next_f32() < 0.80 {
                rng.range(0.96, 1.03)
            } else {
                rng.range(0.65, 0.86)
            };
            let ny = theta.sin();
            let nz = theta.cos();
            let pos = [p.x, y_mid + ny * y_rad * radial, nz * p.z_half * radial];
            let hi = ny > 0.72 || radial < 0.85;
            (pos, [0.0, ny, nz], 0.0, t, hi)
        } else if pick < 0.85 {
            let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            let u = rng.next_f32();
            let v = rng.range(-1.0, 1.0);
            let pt = pectoral_fin_point(u, v, side);
            (
                pt.to_array(),
                [0.0, rng.range(-0.3, 0.3), side * 0.5],
                side,
                0.35 + u * 0.14,
                u > 0.68 || v.abs() > 0.8,
            )
        } else {
            let s = rng.range(-1.0, 1.0);
            let c = rng.range(-1.0, 1.0);
            let pt = tail_fluke_point(s, c);
            (
                pt.to_array(),
                [0.0, rng.range(-0.2, 0.2), s * 0.5],
                0.0,
                0.92,
                s.abs() > 0.68 || c.abs() > 0.75,
            )
        };

        let color = sample_biolum_color(&mut rng, is_highlight && (i % 3 == 0));
        let size = if is_highlight {
            rng.range(0.007, 0.016)
        } else {
            rng.range(0.004, 0.011)
        };

        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color,
            props: [
                rng.range(1.6, 3.6),
                size,
                rng.range(0.32, 0.74),
                if is_highlight { rng.range(1.1, 1.8) } else { rng.range(0.55, 1.05) },
            ],
            meta: [rng.next_f32(), 0.0, part_id, t],
        });
    }

    // 2. 3D Streaming Wake & Wingtip Vortices (kind = 1.0)
    for _ in 0..trail_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t) = if pick < 0.54 {
            let s = rng.range(-1.0, 1.0);
            let pt = tail_fluke_point(s, rng.range(-1.0, -0.4));
            (
                pt.to_array(),
                [-1.0, rng.range(-0.28, 0.28), s * rng.range(0.1, 0.45)],
                0.0,
                0.95,
            )
        } else if pick < 0.80 {
            let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            let u = rng.range(0.45, 1.0);
            let pt = pectoral_fin_point(u, rng.range(-1.0, -0.45), side);
            (
                pt.to_array(),
                [-0.85, rng.range(-0.25, 0.25), side * rng.range(0.15, 0.45)],
                side,
                0.42,
            )
        } else {
            let t = rng.range(0.20, 0.82);
            let p = whale_profile(t);
            let theta = rng.range(0.0, TAU);
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let pos = [p.x, y_mid + theta.sin() * y_rad, theta.cos() * p.z_half];
            (
                pos,
                [-0.75, theta.sin() * 0.25, theta.cos() * 0.25],
                0.0,
                t,
            )
        };

        let is_hi = rng.next_f32() < 0.20;
        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color: sample_biolum_color(&mut rng, is_hi),
            props: [
                rng.range(1.4, 3.2),
                rng.range(0.005, 0.014),
                rng.range(0.34, 0.78),
                rng.range(0.9, 1.65),
            ],
            meta: [rng.next_f32(), 1.0, part_id, t],
        });
    }

    // 3. 3D Floating Aura Stardust (kind = 2.0)
    for _ in 0..ambient_n {
        let r = rng.range(0.55, 2.1);
        let theta = rng.range(0.0, TAU);
        let phi = rng.range(-PI * 0.45, PI * 0.45);
        let pos = [
            r * phi.cos() * theta.cos() - 0.35,
            r * phi.sin() * 0.65,
            r * phi.cos() * theta.sin() * 0.75,
        ];
        let is_hi = rng.next_f32() < 0.15;
        out.push(ParticleInstance {
            position: pos,
            velocity: [rng.range(-0.15, 0.15), rng.range(-0.15, 0.15), rng.range(-0.15, 0.15)],
            color: sample_biolum_color(&mut rng, is_hi),
            props: [
                rng.range(2.5, 5.5),
                rng.range(0.006, 0.016),
                rng.range(0.22, 0.56),
                rng.range(0.85, 1.5),
            ],
            meta: [rng.next_f32(), 2.0, 0.0, 0.5],
        });
    }

    out
}
