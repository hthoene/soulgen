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
//!   stay: they hardly add to the holes, and a rift in the land looks meant.

use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;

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
    }
}

/// Patches of mouths: wavelength of the largest octave in blocks, octaves, flat. Small, so a
/// patch holds one mouth and never a whole torn-open hillside.
const MOUTH_NOISE: (f64, u8, f64) = (32.0, 2, 0.0);
/// The uneven thickness of the cover: the same.
const COVER_NOISE: (f64, u8, f64) = (48.0, 2, 0.0);
/// How much thicker or thinner than [`GroundOptions::cover_blocks`] the cover gets.
const UNEVEN: f32 = 0.35;
/// Blocks over which the caves close below the cover's lower side.
const FADE_BLOCKS: f32 = 8.0;
/// Blocks a mouth's heart takes off the cover: all of it and what fades out below, so the
/// mouth is open well before its heart.
const MOUTH_BLOCKS: f32 = 48.0;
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
/// What a fully closed noise cave gains: more than any of them reaches below rock.
pub const CLOSED: f32 = 1.0;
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
}

impl Ground {
    /// The ground of `options`, drawn from `seed`.
    pub fn new(options: &GroundOptions, seed: WorldSeed) -> Self {
        Self {
            options: options.clone(),
            mouths: Shares::new(mix64(seed.derive("caves.mouths")), MOUTH_NOISE),
            cover: Shares::new(mix64(seed.derive("caves.cover")), COVER_NOISE),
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
        let mouth = self.mouths.inside(self.mouths.sample(x, 0.0, z), share);
        crate::as_f32(self.options.cover_blocks) * uneven - mouth * MOUTH_BLOCKS
    }

    /// The cover over the noodles: whole in the mouths too.
    pub fn noodle_cover(&self) -> f32 {
        crate::as_f32(self.options.cover_blocks)
    }

    /// How far the caves are closed `below` blocks under the open air with `cover` blocks of
    /// closed rock: 0 as in Vanilla, 1 closed.
    #[inline]
    pub fn closing(cover: f32, below: f32) -> f32 {
        ((cover - below) / FADE_BLOCKS + 1.0).clamp(0.0, 1.0)
    }

    /// What the entrances lose (they open wider) `below` blocks under the open air in a mouth
    /// where the cover is `cover`: most under its heart, nothing deep down, a little less than
    /// nothing at its hole.
    #[inline]
    pub fn widening(cover: f32, below: f32) -> f32 {
        let heart = ((-cover - FADE_BLOCKS) / (MOUTH_BLOCKS * 0.4)).clamp(0.0, 1.0);
        let under = (below / MOUTH_ROOF - 1.0).min((MOUTH_DEPTH - below) / FADE_BLOCKS);
        let hole = (2.0 - below / MOUTH_ROOF).clamp(0.0, 1.0);
        MOUTH_WIDTH * heart * under.clamp(0.0, 1.0) - MOUTH_NARROW * hole
    }

    /// The scales of the host's carvers.
    pub fn carver_rules(&self) -> [(&'static str, f32); 2] {
        let carved = self.options.carved;
        [
            ("minecraft:cave", crate::to_f32(carved)),
            (
                "minecraft:cave_extra_underground",
                crate::to_f32(1.0 + (1.0 - carved) * DEEP_SHARE),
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
        assert_eq!(Ground::closing(10.0, 5.0), 1.0);
        assert_eq!(Ground::closing(10.0, 18.0), 0.0);
        assert_eq!(Ground::closing(-FADE_BLOCKS, 0.0), 0.0);
        assert_eq!(Ground::widening(10.0, 30.0), 0.0);
        assert_eq!(Ground::widening(-40.0, 30.0), MOUTH_WIDTH);
        assert_eq!(Ground::widening(-40.0, 5.0), -MOUTH_NARROW);
        assert_eq!(Ground::widening(-40.0, MOUTH_DEPTH), 0.0);
        let vanilla = GroundOptions {
            cover_blocks: 0,
            mouths: 0.0,
            carved: 1.0,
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
