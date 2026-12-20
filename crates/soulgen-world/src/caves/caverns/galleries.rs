//! Karst galleries (C4): 2–4 stacked levels of winding horizontal galleries about 20 blocks
//! apart, keyhole tubes along the zero lines of noise (a network of branches and loops),
//! joined by shafts where two levels cross and by collapsed halls spanning two levels.

use soulgen_noise::Lobes;

use super::{Box3, count, noise2, smoothstep, sub};

/// The most levels.
pub(crate) const LEVELS: usize = 4;
/// Blocks between the network lines of a level.
const SCALE: f64 = 72.0;
/// Blocks of distance per unit of noise near a zero line (about the noise's slope).
const STRETCH: f64 = SCALE * 0.42;
/// Half the height of a gallery's tube.
const TUBE: f64 = 5.0;
/// Depth of the keyhole's slot below the tube.
const SLOT: f64 = 4.0;

/// A stacked gallery system.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Galleries {
    centre: [f64; 2],
    radius: f64,
    /// Y of each level's floor, lowest first; `levels` of them in use.
    floors: [f64; LEVELS],
    levels: usize,
    half_width: f64,
    lobes: Lobes,
    seed: u64,
}

impl Galleries {
    /// A system of `levels` (2–4) levels around `centre`, `radius` across, its lowest floor at
    /// `bottom` and its levels `spacing` blocks apart, drawn from `seed`.
    pub(crate) fn new(
        centre: [f64; 2],
        radius: f64,
        [bottom, spacing]: [f64; 2],
        levels: usize,
        seed: u64,
    ) -> Self {
        let levels = levels.clamp(2, LEVELS);
        let mut floors = [0.0; LEVELS];
        for (k, f) in floors.iter_mut().enumerate() {
            *f = bottom + count(k) * spacing + 3.0 * super::noise1(sub(seed, 1), count(k), 1.0);
        }
        Self {
            centre,
            radius,
            floors,
            levels,
            half_width: super::between(seed, 2, 3.0, 4.5),
            lobes: Lobes::new(sub(seed, 3), 2, 5),
            seed,
        }
    }

    /// The number of its levels.
    #[cfg(test)]
    pub(crate) fn levels(&self) -> usize {
        self.levels
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        let top = self.floors.get(self.levels - 1).copied().unwrap_or(0.0);
        Box3::around(
            self.centre,
            self.radius * 1.2 + 2.0,
            self.floors[0] - SLOT - 6.0,
            top + 2.0 * TUBE + 10.0,
        )
    }

    /// How far `(x, z)` lies from the network of level `k`, in blocks.
    fn line(&self, k: usize, x: f64, z: f64) -> f64 {
        let s = sub(self.seed, 10 + k as u64);
        let main = noise2(s, x, z, SCALE).abs();
        let branch = noise2(sub(s, 1), x, z, SCALE * 0.6).abs() * 1.6;
        main.min(branch) * STRETCH
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let [x, y, z] = pos;
        let (dx, dz) = (x - self.centre[0], z - self.centre[1]);
        let rho = dx.hypot(dz) / (self.radius * (1.0 + 0.2 * self.lobes.towards(dx, dz)));
        // Galleries end in rock before the rim, narrowing out.
        let fade = 1.0 - smoothstep(0.7, 1.0, rho);
        if fade <= 0.0 {
            return -(rho - 1.0).max(0.0) * self.radius - 1.0;
        }
        let collapse = smoothstep(0.45, 0.75, noise2(sub(self.seed, 4), x, z, 90.0));
        let mut best = super::ROCK;
        let mut below: Option<f64> = None;
        for k in 0..self.levels {
            let floor = self.floors[k] + 3.0 * noise2(sub(self.seed, 20 + k as u64), x, z, 41.0);
            let dist = self.line(k, x, z);
            let half = self.half_width * fade * (1.0 + 1.2 * collapse);
            let middle = floor + TUBE;
            let tube = (half - dist).min(TUBE - (y - middle).abs());
            let slot = (0.55 * half - dist)
                .min(y - (floor - SLOT))
                .min(floor + 1.0 - y);
            best = best.max(tube).max(slot);
            // Where this level crosses the one below, or a hall collapsed, a shaft joins them.
            if let Some(low) = below {
                let join = (half - dist.max(self.line(k - 1, x, z)))
                    .max(collapse * 2.0 * half - dist - 2.0)
                    .min(y - low)
                    .min(middle - y);
                best = best.max(join);
            }
            below = Some(floor);
        }
        best
    }
}
