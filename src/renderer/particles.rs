//! Reusable GPU-instanced starfield & dissolving-wake particle engine.
//!
//! Matches the reference aesthetic:
//! - Thousands of crisp tiny ice-white, periwinkle-blue, and turquoise pinpoint
//!   stars carpeting the sleek whale body, dorsal ridge, jaw, and long flippers
//! - Dramatic billowing S-wave stardust cloud dissolving organically off the
//!   tail flukes with clean transparency (no hazy background fog)

use std::f32::consts::TAU;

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

/// Generate Mode A (2D side-view) starfield body particles and billowing tail
/// dispersion cloud matching the reference image.
pub fn build_particles_2d(density: ParticleDensity) -> Vec<ParticleInstance> {
    let total = density.particle_count();
    let surface_n = (total * 56) / 100;
    let trail_n = (total * 40) / 100;
    let ambient_n = total.saturating_sub(surface_n + trail_n);

    let mut out = Vec::with_capacity(total);
    let mut rng = FastRng::new(0x484F_4C4F_5748_414C);

    // 1. Crisp Starfield Body, Luminous Jaw & Flipper Particles (kind = 0.0)
    for _ in 0..surface_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t, is_cyan) = if pick < 0.76 {
            let t = rng.next_f32().powf(0.84) * 0.90;
            let p = whale_profile(t);
            let edge_bias = if rng.next_f32() < 0.42 {
                let sgn = if rng.next_f32() < 0.50 { 1.0 } else { -1.0 };
                sgn * rng.range(0.75, 1.0)
            } else {
                rng.range(-1.0, 1.0)
            };
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let y = y_mid + edge_bias * y_rad;
            let z = rng.range(-0.03, 0.05);
            // Bright turquoise-cyan concentrated along ventral jaw & throat!
            let is_jaw_cyan = t < 0.46 && edge_bias < -0.58;
            (
                [p.x, y, z],
                [rng.range(-0.3, 0.3), edge_bias * 0.5, rng.range(-0.2, 0.2)],
                0.0,
                t,
                is_jaw_cyan,
            )
        } else if pick < 0.90 {
            // Swept humpback pectoral flipper particles
            let is_back = rng.next_f32() < 0.20;
            let u = rng.next_f32();
            let v = if rng.next_f32() < 0.52 {
                (if rng.next_f32() < 0.5 { 1.0 } else { -1.0 }) * rng.range(0.72, 1.0)
            } else {
                rng.range(-1.0, 1.0)
            };
            let pt = fin_2d_point(u, v, is_back);
            (
                pt.to_array(),
                [rng.range(-0.2, 0.2), rng.range(-0.3, 0.3), 0.1],
                if is_back { -1.0 } else { 1.0 },
                0.32 + u * 0.14,
                v > 0.72 && !is_back,
            )
        } else {
            // Arched tail fluke stars
            let s = rng.range(-1.0, 1.0);
            let c = rng.range(-1.0, 1.0);
            let pt = fluke_2d_point(s, c);
            (
                pt.to_array(),
                [rng.range(-0.2, 0.2), s * 0.4, 0.1],
                0.0,
                0.92,
                false,
            )
        };

        let color = sample_biolum_color(&mut rng, is_cyan);
        let size = if is_cyan {
            rng.range(0.0055, 0.0115)
        } else {
            rng.range(0.0038, 0.0092)
        };

        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color,
            props: [
                rng.range(1.6, 3.6),
                size,
                rng.range(0.45, 0.96),
                if is_cyan { rng.range(1.25, 1.85) } else { rng.range(0.80, 1.45) },
            ],
            meta: [rng.next_f32(), 0.0, part_id, t],
        });
    }

    // 2. Dramatic Dissolving Tail Nebula & Swirling Ribbon Wake (kind = 1.0)
    // Concentrated right behind the tail flukes in curved upper & lower swirling stardust ribbons!
    for _ in 0..trail_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t) = if pick < 0.82 {
            // Swirling twin-eddy tail dispersion cloud (matches the iconic dissolving wake in reference)
            let s = rng.range(-1.0, 1.0);
            let pt = fluke_2d_point(s, rng.range(-1.0, -0.25));
            // Upper eddy curls slightly upward, lower stream billows downward in an S-ribbon
            let ribbon_y = if rng.next_f32() < 0.58 {
                rng.range(-0.55, -0.05) // dramatic sweeping lower stardust ribbon
            } else {
                rng.range(0.04, 0.36)   // crisp upper fluke plume
            };
            (
                pt.to_array(),
                [-1.0, ribbon_y, rng.range(-0.12, 0.12)],
                0.0,
                0.95,
            )
        } else {
            // Delicate stardust shedding from the long pectoral flipper trailing edge
            let u = rng.range(0.35, 1.0);
            let pt = fin_2d_point(u, rng.range(-1.0, -0.5), false);
            (
                pt.to_array(),
                [-0.65, rng.range(-0.18, 0.12), 0.0],
                1.0,
                0.42,
            )
        };

        let is_cyan = rng.next_f32() < 0.12;
        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color: sample_biolum_color(&mut rng, is_cyan),
            props: [
                rng.range(1.3, 2.9),
                rng.range(0.0040, 0.0105),
                rng.range(0.42, 0.92),
                rng.range(0.95, 1.60),
            ],
            meta: [rng.next_f32(), 1.0, part_id, t],
        });
    }

    // 3. Sparse Crisp Distant Starlight Specks (kind = 2.0 — kept clean & subtle)
    for _ in 0..ambient_n {
        let pos = [
            rng.range(-2.0, 1.3),
            rng.range(-0.65, 0.65),
            rng.range(-0.12, 0.12),
        ];
        let is_cyan = rng.next_f32() < 0.12;
        out.push(ParticleInstance {
            position: pos,
            velocity: [rng.range(-0.12, 0.12), rng.range(-0.12, 0.12), 0.0],
            color: sample_biolum_color(&mut rng, is_cyan),
            props: [
                rng.range(2.8, 5.5),
                rng.range(0.0038, 0.0085),
                rng.range(0.28, 0.68),
                rng.range(0.85, 1.35),
            ],
            meta: [rng.next_f32(), 2.0, 0.0, 0.5],
        });
    }

    out
}

/// Generate Mode B (3D volumetric) starfield surface particles and 3D swirling
/// tail dispersion nebula.
pub fn build_particles_3d(density: ParticleDensity) -> Vec<ParticleInstance> {
    let total = density.particle_count();
    let surface_n = (total * 56) / 100;
    let trail_n = (total * 40) / 100;
    let ambient_n = total.saturating_sub(surface_n + trail_n);

    let mut out = Vec::with_capacity(total);
    let mut rng = FastRng::new(0x3344_5748_414C_4533);

    // 1. 3D Starfield Whale Surface Particles (kind = 0.0)
    for _ in 0..surface_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t, is_cyan) = if pick < 0.72 {
            let t = rng.next_f32().powf(0.86) * 0.90;
            let p = whale_profile(t);
            let theta = rng.range(0.0, TAU);
            let y_mid = 0.5 * (p.y_top + p.y_bot);
            let y_rad = 0.5 * (p.y_top - p.y_bot);
            let radial = if rng.next_f32() < 0.86 {
                rng.range(0.97, 1.02)
            } else {
                rng.range(0.70, 0.88)
            };
            let ny = theta.sin();
            let nz = theta.cos();
            let pos = [p.x, y_mid + ny * y_rad * radial, nz * p.z_half * radial];
            let is_jaw_cyan = t < 0.46 && ny < -0.55;
            (pos, [0.0, ny, nz], 0.0, t, is_jaw_cyan)
        } else if pick < 0.88 {
            let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            let u = rng.next_f32();
            let v = rng.range(-1.0, 1.0);
            let pt = pectoral_fin_point(u, v, side);
            (
                pt.to_array(),
                [0.0, rng.range(-0.2, 0.2), side * 0.4],
                side,
                0.32 + u * 0.14,
                v > 0.72,
            )
        } else {
            let s = rng.range(-1.0, 1.0);
            let c = rng.range(-1.0, 1.0);
            let pt = tail_fluke_point(s, c);
            (
                pt.to_array(),
                [0.0, rng.range(-0.2, 0.2), s * 0.4],
                0.0,
                0.92,
                false,
            )
        };

        let color = sample_biolum_color(&mut rng, is_cyan);
        let size = if is_cyan {
            rng.range(0.006, 0.0125)
        } else {
            rng.range(0.0042, 0.0098)
        };

        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color,
            props: [
                rng.range(1.6, 3.6),
                size,
                rng.range(0.45, 0.94),
                if is_cyan { rng.range(1.25, 1.85) } else { rng.range(0.80, 1.45) },
            ],
            meta: [rng.next_f32(), 0.0, part_id, t],
        });
    }

    // 2. 3D Swirling Tail Dispersion Cloud & Wingtip Vortices (kind = 1.0)
    for _ in 0..trail_n {
        let pick = rng.next_f32();
        let (pos, vel, part_id, t) = if pick < 0.80 {
            let s = rng.range(-1.0, 1.0);
            let pt = tail_fluke_point(s, rng.range(-1.0, -0.3));
            let ribbon_y = if rng.next_f32() < 0.56 {
                rng.range(-0.52, -0.04)
            } else {
                rng.range(0.04, 0.34)
            };
            (
                pt.to_array(),
                [-1.0, ribbon_y, s * rng.range(0.15, 0.48)],
                0.0,
                0.95,
            )
        } else {
            let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
            let u = rng.range(0.45, 1.0);
            let pt = pectoral_fin_point(u, rng.range(-1.0, -0.45), side);
            (
                pt.to_array(),
                [-0.75, rng.range(-0.22, 0.16), side * rng.range(0.12, 0.38)],
                side,
                0.42,
            )
        };

        let is_cyan = rng.next_f32() < 0.14;
        out.push(ParticleInstance {
            position: pos,
            velocity: vel,
            color: sample_biolum_color(&mut rng, is_cyan),
            props: [
                rng.range(1.3, 2.9),
                rng.range(0.0044, 0.0110),
                rng.range(0.42, 0.90),
                rng.range(0.95, 1.60),
            ],
            meta: [rng.next_f32(), 1.0, part_id, t],
        });
    }

    // 3. Sparse 3D Starlight Specks (kind = 2.0)
    for _ in 0..ambient_n {
        let r = rng.range(0.55, 1.85);
        let theta = rng.range(0.0, TAU);
        let phi = rng.range(-1.1, 1.1);
        let pos = [
            r * phi.cos() * theta.cos() - 0.30,
            r * phi.sin() * 0.55,
            r * phi.cos() * theta.sin() * 0.65,
        ];
        let is_cyan = rng.next_f32() < 0.12;
        out.push(ParticleInstance {
            position: pos,
            velocity: [rng.range(-0.12, 0.12), rng.range(-0.12, 0.12), rng.range(-0.12, 0.12)],
            color: sample_biolum_color(&mut rng, is_cyan),
            props: [
                rng.range(2.8, 5.5),
                rng.range(0.0040, 0.0090),
                rng.range(0.28, 0.65),
                rng.range(0.85, 1.35),
            ],
            meta: [rng.next_f32(), 2.0, 0.0, 0.5],
        });
    }

    out
}
