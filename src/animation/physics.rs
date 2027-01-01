//! Deterministic PRNG and hydrodynamic wake/particle kinematics parameters
//! shared between CPU particle seeding and GPU shader animation.

/// Fast deterministic SplitMix64 / XorShift PRNG so particle seeding requires
/// zero external random crates and produces consistent bioluminescent layouts.
#[derive(Debug, Clone)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Uniform float in `[min, max)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

/// Holographic starfield palette: crisp ice-white sparks, periwinkle cobalt-blue
/// stardust, and vivid turquoise-cyan highlights for the throat/jaw & edges.
pub fn sample_biolum_color(rng: &mut FastRng, is_cyan_accent: bool) -> [f32; 3] {
    if is_cyan_accent {
        // Vivid luminous turquoise-cyan (ventral jaw, throat & bright accents)
        return [
            rng.range(0.05, 0.25),
            rng.range(0.88, 1.00),
            1.0,
        ];
    }
    let pick = rng.next_f32();
    if pick < 0.36 {
        // Crisp starlight ice-white / pale blue
        [
            rng.range(0.76, 0.94),
            rng.range(0.86, 0.97),
            1.0,
        ]
    } else if pick < 0.72 {
        // Ethereal periwinkle / electric cobalt blue
        [
            rng.range(0.28, 0.56),
            rng.range(0.56, 0.80),
            1.0,
        ]
    } else {
        // Deep neon sapphire-cyan
        [
            rng.range(0.08, 0.28),
            rng.range(0.45, 0.78),
            1.0,
        ]
    }
}
