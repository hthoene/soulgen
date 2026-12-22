//! The closed ground over the caves (`docs/design/caves.md`, "The closed ground").
//!
//! Vanilla's noise caves (entrances, spaghetti, noodles) run on up to the ground and break
//! through it wherever they meet it, and its carved caves start at every height up to Y 180.
//! In SoulGen's strong relief that riddled the land with holes. So the ground stays closed:
//!
//! - **Cover**: the noise caves close towards the open air, over a cover of rock of uneven
//!   thickness ([`Ground::cover`]), counted from the lowest ground around a column, so cliffs
//!   and slopes are as whole as plains. SoulGen's own caverns carve through it.
//! - **Mouths**: in small ragged patches of land the cover thins out to nothing; what caves reach the
//!   ground there open as in Vanilla and widen below, so they lead down; only the noodles,
//!   narrow slits, stay closed there too.
//! - **Carvers** ([`Ground::carver_rules`]): the carved caves that start at any height give way
//!   to more of those that start below Y 47, so the caves as a whole keep their room. Ravines
//!   stay: they hardly add to the holes, and a rift in the land looks meant. SoulGen carves
//!   them itself, with rugged walls ([`super::ravines`]).

use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;
use soulgen_noise::{gradient2, gradient3};

use super::character::Shares;

soulgen_config::options! {
    /// The closed ground: how far Vanilla's caves keep off the open air.
    pub struct GroundOptions {
        /// Blocks of rock below the ground that Vanilla's noise caves leave closed, on
        /// average; 0 leaves the ground as open as Vanilla's.
        pub cover_blocks: i32 = 10, 0..=64;
        /// Share of the land whose cover thins out, so caves open there as natural mouths.
        pub mouths: f64 = 0.5, 0.0..=1.0;
        /// Share of Vanilla's carved caves that still start near the ground; the rest start
        /// deep down instead.
        pub carved: f64 = 0.0, 0.0..=1.0;
        /// How rugged the walls of ravines are: ledges, bulges and gullies up to a few blocks
        /// deep; 0 leaves ravines to Vanilla, long and straight.
        pub ravine_relief: f64 = 1.0, 0.0..=1.0;
    }
}

/// Patches of mouths: wavelength of the largest octave in blocks, octaves, flat. Small, so a
/// patch holds one mouth and never a whole torn-open hillside.
const MOUTH_NOISE: (f64, u8, f64) = (32.0, 2, 0.0);
/// The uneven thickness of the cover: the same.
const COVER_NOISE: (f64, u8, f64) = (48.0, 2, 0.0);
/// How much thicker or thinner than [`GroundOptions::cover_blocks`] the cover gets.
const UNEVEN: f32 = 0.35;
/// Blocks below the cover's lower side down to which the caves stay closed.
const FADE_BLOCKS: f32 = 7.0;
/// Blocks a mouth's heart takes off the cover beyond all of it and what stays closed below, so
/// the mouth is open well before its heart. No more than that: the cover slants down around a
/// mouth instead of cutting its caves off straight.
const MOUTH_OPEN: f32 = 6.5;
/// How many blocks beyond open the cover is where a mouth is at its widest.
const MOUTH_HEART: f32 = 8.0;
/// The share of a patch of mouths in its heart: it opens over about a third of its width, so no
/// cave ends in an upright wall along its outline.
const MOUTH_CORE: f32 = 0.45;
/// How much more land than [`GroundOptions::mouths`] the patches take with their rims, where
/// the cover is still whole.
const MOUTH_RIMS: f32 = 1.7;
/// Blocks of closed rock the cover loses per block across where it ends at once: at least and
/// at most, by a noise, so the slope runs in bays and spurs even along a straight river.
const SLANT: (f32, f32) = (0.8, 1.6);
/// The wavelength of that noise in blocks.
const SLANT_NOISE: f64 = 26.0;
/// How much thicker or thinner the cover gets from place to place along its lower side, in
/// blocks, and in forms how wide and how high: even a slanting cover would end in smooth walls.
const BEND: (f32, f64, f64) = (9.0, 8.0, 11.0);
/// How much more or less than [`CLOSED_MOST`] the density of the closed rock gets there. Across
/// one of the host's cells both the rock and the air reach their most, so only its density
/// decides where between two corners a wall stands: always the same would be a plane.
const UNEVEN_ROCK: f32 = 0.8;
/// Blocks above the open air up to which the closed rock is uneven.
const BEND_ABOVE: f32 = 8.0;
/// Blocks below the ground where mouths start to open wider, fully so twice as deep: the hole
/// itself stays no bigger than Vanilla's, no hall caves in.
const MOUTH_ROOF: f32 = 12.0;
/// Blocks below the ground down to which mouths open wider.
const MOUTH_DEPTH: f32 = 72.0;
/// What the entrances lose under a mouth's heart: their winding tunnels get about twice as
/// wide, so a mouth leads down rather than ending behind its hole.
const MOUTH_WIDTH: f32 = 0.08;
/// What the entrances gain at the hole itself: big ones get a little narrower than Vanilla's.
const MOUTH_NARROW: f32 = 0.015;
/// The density of the closed rock per block from its edge: about the slope of the noise caves
/// themselves. Their air is shallow (-0.1 at its deepest), so beside steeper rock the host's
/// interpolation would snap every wall to the corners of its cells: flat planes.
const CLOSED_SLOPE: f32 = 0.025;
/// The most density of the closed rock: about as far from 0 as the caves' air beside it.
pub const CLOSED_MOST: f32 = 0.1;
/// How many more of the carved caves that start deep (`cave_extra_underground`, 0.07 per chunk
/// in 104 blocks of height) stand in for those that start at any height (`cave`, 0.15 in 237):
/// 0.94 times as many keep the deep as full of them as in Vanilla, the rest makes up for the
/// noise caves the cover closes.
const DEEP_SHARE: f64 = 1.3;

/// The closed ground of a world.
#[derive(Debug)]
pub struct Ground {
    options: GroundOptions,
    mouths: Shares,
    cover: Shares,
    slant: u64,
    bend: u64,
}

impl Ground {
    /// The ground of `options`, drawn from `seed`.
    pub fn new(options: &GroundOptions, seed: WorldSeed) -> Self {
        Self {
            options: options.clone(),
            mouths: Shares::new(mix64(seed.derive("caves.mouths")), MOUTH_NOISE),
            cover: Shares::new(mix64(seed.derive("caves.cover")), COVER_NOISE),
            slant: mix64(seed.derive("caves.slant")),
            bend: mix64(seed.derive("caves.bend")),
        }
    }

    /// Whether any ground is closed.
    pub fn closes(&self) -> bool {
        self.options.cover_blocks > 0
    }

    /// Blocks of rock the noise caves leave closed below the ground at `(x, z)`; 0 or less in
    /// the middle of a mouth, of which only `dry` land has any.
    pub fn cover(&self, x: i32, z: i32, dry: bool) -> f32 {
        let (x, z) = (f64::from(x), f64::from(z));
        let uneven = 1.0 + UNEVEN * (2.0 * self.cover.sample(x, 0.0, z)).clamp(-1.0, 1.0);
        let share = if dry {
            crate::to_f32(self.options.mouths)
        } else {
            0.0
        };
        let mouth = self.mouths.inside(
            self.mouths.sample(x, 0.0, z),
            share * MOUTH_RIMS,
            MOUTH_CORE,
        );
        let blocks = crate::as_f32(self.options.cover_blocks);
        let open = blocks * (1.0 + UNEVEN) + FADE_BLOCKS + MOUTH_OPEN;
        blocks * uneven - mouth * open
    }

    /// Blocks of rock the cover loses per block away from where it ends at once, for the edge at
    /// block `at`.
    pub fn slant(&self, at: [i32; 2]) -> f32 {
        let [x, z] = at.map(|v| f64::from(v) / SLANT_NOISE);
        let noise = crate::to_f32(gradient2(self.slant, x, z));
        SLANT.0 + (SLANT.1 - SLANT.0) * (0.5 + noise).clamp(0.0, 1.0)
    }

    /// The cover over the noodles: whole in the mouths too.
    pub fn noodle_cover(&self) -> f32 {
        crate::as_f32(self.options.cover_blocks)
    }

    /// The closed rock as a density (positive: rock) `below` blocks under the open air with
    /// `cover` blocks of it: the caves are what is left of the host's outside it.
    #[inline]
    pub fn closed(cover: f32, below: f32) -> f32 {
        (CLOSED_SLOPE * (cover + FADE_BLOCKS - below)).min(CLOSED_MOST)
    }

    /// [`Self::closed`] at block `at`, uneven: the lower side of the cover bent in and out and
    /// its rock now denser, now less.
    #[inline]
    pub fn bent(&self, at: [i32; 3], cover: f32, below: f32) -> f32 {
        let (most, wide, high) = BEND;
        if below < -BEND_ABOVE || Self::closed(cover + most, below) <= 0.0 {
            return Self::closed(cover, below);
        }
        let [x, y, z] = at.map(f64::from);
        let noise = crate::to_f32(gradient3(self.bend, x / wide, y / high, z / wide));
        let noise = (2.0 * noise).clamp(-1.0, 1.0);
        (CLOSED_SLOPE * (cover + most * noise + FADE_BLOCKS - below))
            .min(CLOSED_MOST * (1.0 + UNEVEN_ROCK * noise))
    }

    /// What the entrances lose (they open wider) `below` blocks under the open air in a mouth
    /// where the cover is `cover`: most under its heart, nothing deep down, a little less than
    /// nothing at its hole.
    #[inline]
    pub fn widening(cover: f32, below: f32) -> f32 {
        let heart = ((-cover - FADE_BLOCKS) / MOUTH_HEART).clamp(0.0, 1.0);
        let under = (below / MOUTH_ROOF - 1.0).min((MOUTH_DEPTH - below) / MOUTH_ROOF);
        let hole = (2.0 - below / MOUTH_ROOF).clamp(0.0, 1.0);
        MOUTH_WIDTH * heart * under.clamp(0.0, 1.0) - MOUTH_NARROW * hole
    }

    /// The scales of the host's carvers.
    pub fn carver_rules(&self) -> [(&'static str, f32); 3] {
        let carved = self.options.carved;
        [
            ("minecraft:cave", crate::to_f32(carved)),
            (
                "minecraft:cave_extra_underground",
                crate::to_f32(1.0 + (1.0 - carved) * DEEP_SHARE),
            ),
            (
                "minecraft:canyon",
                if self.options.ravine_relief > 0.0 {
                    0.0
                } else {
                    1.0
                },
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ground is closed almost everywhere and open in the share of land its mouths take;
    /// with the options at Vanilla's values nothing changes.
    #[test]
    fn the_ground_is_closed_but_for_its_mouths() {
        let options = GroundOptions {
            mouths: 0.15,
            ..GroundOptions::default()
        };
        let ground = Ground::new(&options, WorldSeed::new(3));
        let covers: Vec<f32> = (0..10_000)
            .map(|i| ground.cover(i % 100 * 40, i / 100 * 40, true))
            .collect();
        let open = covers.iter().filter(|c| **c <= -FADE_BLOCKS).count();
        assert!((600..1600).contains(&open), "{open} of 10000 open");
        let whole = covers.iter().filter(|c| **c >= 6.0).count();
        assert!(whole > 7_800, "{whole} of 10000 whole");
        assert!(ground.cover(0, 0, false) >= 6.0);
        assert_eq!(Ground::closed(10.0, 5.0), CLOSED_MOST);
        assert!(Ground::closed(10.0, 18.0) < 0.0);
        assert!(Ground::closed(-FADE_BLOCKS, 0.0) <= 0.0);
        assert_eq!(Ground::widening(10.0, 30.0), 0.0);
        assert_eq!(Ground::widening(-40.0, 30.0), MOUTH_WIDTH);
        assert_eq!(Ground::widening(-40.0, 5.0), -MOUTH_NARROW);
        assert_eq!(Ground::widening(-40.0, MOUTH_DEPTH), 0.0);
        // Bent, the cover's lower side moves by blocks and no more than that.
        let bent = |x: i32, below| ground.bent([x * 5, 40, x * 3], 10.0, below);
        assert!((0..1000).all(|x| bent(x, 4.0) > 0.0 && bent(x, 27.0) < 0.0));
        let rock = (0..1000).filter(|x| bent(*x, 17.0) > 0.0).count();
        assert!((300..700).contains(&rock), "{rock} of 1000 rock");
        let vanilla = GroundOptions {
            cover_blocks: 0,
            mouths: 0.0,
            carved: 1.0,
            ravine_relief: 0.0,
        };
        let vanilla = Ground::new(&vanilla, WorldSeed::new(3));
        assert!(!vanilla.closes());
        assert!(
            vanilla
                .carver_rules()
                .iter()
                .all(|(_, scale)| (*scale - 1.0).abs() < 1e-6)
        );
    }
}
