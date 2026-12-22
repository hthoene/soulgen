//! The character of each province's caves (`docs/design/caves.md`, R1): how it changes
//! Vanilla's cave mix, and its cave biome ([`super::biomes`]).
//!
//! Vanilla's caves stay the everyday fabric; each province shifts their mix through the
//! wrapped cave functions of the host's noise settings:
//!
//! - **noodles, spaghetti and entrances** move by an offset (negative opens more and wider
//!   ones, positive closes them): labyrinths get more winding passages, cavern countries and
//!   quiet rock fewer. The walls of the latter two also get a relief
//!   ([`CaveCharacter::uneven`]);
//! - **rooms**: the entrances take an air field of their own (`min`), big flat halls from a
//!   low noise where it is highest, covering a share of the rock inside the province's hall
//!   districts: patches of a few hundred blocks where a broad noise is highest, so halls
//!   gather in some places and leave others without any. Cavern countries lie largely in
//!   districts, karst and volcanic land partly, the other characters seldom, quiet rock never;
//! - **floods**: the aquifers' floodedness rises in drowned provinces and karst, so more of
//!   their passages lie under water, and falls in dry sandstone and volcanic land;
//! - **fill**: the pillars take a rock field of their own (`max`), solid where a noise is
//!   highest, covering a share of the rock: quiet rock fills most of Vanilla's caves, so long
//!   quiet stretches remain; labyrinths fill some of the cheese, leaving passages. Hall
//!   districts keep their halls open: the fill fades out where they begin.
//!
//! Each character's values blend over the provinces' borders and scale with the provinces'
//! strength; the configured cave volume scales rooms up and fill down. Rooms and fill keep off
//! the ground (the top [`ROOF_BLOCKS`]) and the dimension's floor, so no new hole opens to the
//! sky and the bedrock stays closed.

use soulgen_core::cave::Character;
use soulgen_core::field::WorldModel;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::mix64;
use soulgen_noise::{Fractal, FractalParams, gradient3};

use super::CavesConfig;
use super::biomes::{self, CaveBiome};
use super::ground::Ground;
use super::provinces::Provinces;

/// The values a province gives Vanilla's caves, per column: offsets on noodles, spaghetti and
/// entrances, the share of rock its rooms take and the share its fill closes.
pub type Modulation = [f32; 6];
/// [`Modulation`]: the offset on the noodles.
pub const NOODLE: usize = 0;
/// [`Modulation`]: the offset on the spaghetti.
pub const SPAGHETTI: usize = 1;
/// [`Modulation`]: the offset on the entrances.
pub const ENTRANCES: usize = 2;
/// [`Modulation`]: the share of rock the rooms take (inside hall districts).
pub const ROOMS: usize = 3;
/// [`Modulation`]: the share of rock the fill closes.
pub const FILL: usize = 4;
/// [`Modulation`]: the offset on the aquifers' floodedness (positive: more cells flooded).
pub const FLOOD: usize = 5;

/// Each character's [`Modulation`], by [`Character::ALL`]; its rooms apply inside its hall
/// districts ([`DISTRICTS`]). More passages come from noodles rather than from wider spaghetti
/// and entrances: the wider those are, the larger the flat stretches of their walls.
const PROFILES: [Modulation; 8] = [
    // Labyrinth: more and wider spaghetti and noodles, some of the cheese filled.
    [-0.017, -0.02, -0.015, 0.3, 0.15, 0.0],
    // Cavern country: big halls instead of passages.
    [0.06, 0.1, 0.08, 0.2, 0.3, 0.0],
    // Karst: galleries, a few halls, wetter.
    [-0.008, -0.01, -0.01, 0.3, 0.1, 0.1],
    // Drowned: Vanilla's mix, a little quieter, more of it under water.
    [0.0, 0.0, 0.0, 0.3, 0.1, 0.3],
    // Volcanic: some halls, fewer noodles, dry.
    [0.015, 0.02, 0.0, 0.3, 0.1, -0.3],
    // Frozen: fewer, quieter caves.
    [0.01, 0.02, 0.0, 0.3, 0.15, 0.0],
    // Sandstone: dry, some passages.
    [0.0, -0.005, 0.0, 0.3, 0.2, -0.3],
    // Quiet rock: few caves (×0.4).
    [0.05, 0.1, 0.1, 0.0, 0.6, 0.0],
];

/// The share of each character's land its hall districts cover, by [`Character::ALL`].
const DISTRICTS: [f32; 8] = [0.065, 0.52, 0.2, 0.065, 0.2, 0.065, 0.065, 0.0];
/// Hall districts: wavelength of the largest octave in blocks and octaves (flat: a map).
const DISTRICT_NOISE: (f64, u8, f64) = (560.0, 3, 0.0);
/// Sulfur springs: wavelength of the largest octave in blocks and octaves of the noise whose
/// highest spots let a sulfur province's caves come up to the ground (flat: a map).
const SPRING_NOISE: (f64, u8, f64) = (160.0, 3, 0.0);
/// The share of a sulfur province's land its springs cover.
const SPRING_SHARE: f32 = 0.05;
/// Blocks above the ground the cave level rises at a spring's heart: the biome table's depth
/// input on the ground reaches 0.3 there, inside the band of its cave biomes.
const SPRING_LIFT: f32 = 40.0;
/// The share of a district at its heart, where its rooms take their full share; they fade in
/// from its edge over dozens of blocks, so no hall ends in an upright wall along the outline.
const DISTRICT_CORE: f32 = 0.5;
/// The share of a sulfur spring at its heart.
const SPRING_CORE: f32 = 0.95;

/// Blocks below the ground where rooms and fill stop: the ground and its mouths stay Vanilla's.
pub const ROOF_BLOCKS: f32 = 20.0;
/// Blocks over which rooms and fill fade in below [`ROOF_BLOCKS`] and above the floor.
const FADE_BLOCKS: f32 = 16.0;
/// Blocks above the dimension's minimum where rooms and fill stop.
const FLOOR_BLOCKS: f32 = 6.0;
/// Rooms: wavelength of the largest octave in blocks, octaves, and how much flatter than wide.
const ROOM_NOISE: (f64, u8, f64) = (96.0, 2, 2.0);
/// Fill: the same.
const FILL_NOISE: (f64, u8, f64) = (40.0, 2, 1.5);
/// Density of the rooms per unit of noise beyond the threshold: steep enough that the host's
/// interpolation keeps the field's outline. Rooms and fill stay within ±1, as Vanilla's cave
/// functions do, so the structures' beards still keep them encased.
const STEEPNESS: f32 = 6.0;
/// The same of the fill: about the slope of the shallow noise caves it cuts (-0.1 at their
/// deepest). Steeper rock would snap the cuts to the corners of the host's cells: flat walls.
const FILL_STEEPNESS: f32 = 1.0;
/// The most density of the fill: about as far from 0 as the caves' air beside it.
pub const FILL_MOST: f32 = 0.15;
/// The relief in the walls of the entrances and the spaghetti: its wavelength in blocks.
const RELIEF_BLOCKS: f64 = 16.0;
/// The most density the relief adds or takes: under half of what the caves' air has at its
/// deepest, so it bends their walls by a few blocks and neither closes nor tears them open.
const RELIEF: f32 = 0.04;
/// The least density at which the host takes pillars for rock.
const PILLAR: f32 = 0.03;
/// The smallest share of rooms or fill worth sampling a noise for.
const MIN_SHARE: f32 = 0.001;
/// Points of a noise sampled for its quantiles.
const QUANTILE_POINTS: u32 = 4096;

/// A noise with its quantiles: which value a share of the volume lies above.
#[derive(Debug)]
pub(super) struct Shares {
    noise: Fractal,
    flatten: f64,
    /// Sorted samples.
    sorted: Vec<f32>,
}

impl Shares {
    pub(super) fn new(seed: u64, (wavelength, octaves, flatten): (f64, u8, f64)) -> Self {
        let noise = Fractal::new(
            seed,
            FractalParams {
                octaves,
                frequency: 1.0 / wavelength,
                ..FractalParams::default()
            },
        );
        let mut sorted: Vec<f32> = (0..QUANTILE_POINTS)
            .map(|i| {
                let h = mix64(seed ^ u64::from(i));
                // Points spread far apart: nearly independent samples of the noise.
                #[expect(clippy::cast_precision_loss, reason = "hash bits as a coordinate")]
                let at = |shift: u32| ((h >> shift) & 0xffff) as f64 * 37.3;
                crate::to_f32(noise.sample3(at(0), at(16), at(32)))
            })
            .collect();
        sorted.sort_by(f32::total_cmp);
        Self {
            noise,
            flatten,
            sorted,
        }
    }

    /// The value above which `share` of the volume lies.
    fn threshold(&self, share: f32) -> f32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "an index into the samples"
        )]
        let i = ((1.0 - share.clamp(0.0, 1.0)) * (self.sorted.len() - 1) as f32).round() as usize;
        self.sorted.get(i).copied().unwrap_or(f32::INFINITY)
    }

    /// The noise at `(x, y, z)`.
    pub(super) fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        crate::to_f32(self.noise.sample3(x, y * self.flatten, z))
    }

    /// How far the noise at `(x, y, z)` lies above the threshold of `share`.
    fn above(&self, x: f64, y: f64, z: f64, share: f32) -> f32 {
        self.sample(x, y, z) - self.threshold(share)
    }

    /// How far a noise `value` lies inside the part `share` of the volume covers: 0 outside, 1
    /// in the share `core` of it at its heart, between at its edge.
    pub(super) fn inside(&self, value: f32, share: f32, core: f32) -> f32 {
        if share <= 0.0 {
            return 0.0;
        }
        let (edge, core) = (self.threshold(share), self.threshold(share * core));
        ((value - edge) / (core - edge).max(f32::EPSILON)).clamp(0.0, 1.0)
    }
}

/// The character of a world's caves: its provinces with their modulation and cave biomes.
#[derive(Debug)]
pub struct CaveCharacter {
    provinces: Provinces,
    strength: f32,
    volume: f32,
    biome_factors: Option<[f64; 4]>,
    rooms: Shares,
    fill: Shares,
    districts: Shares,
    springs: Shares,
    ground: Ground,
    relief: u64,
    min_y: f32,
    lined: bool,
}

/// The rock a province lines its caves with ([`super::materials`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lining {
    /// Sandstone and smooth sandstone with sand floors: below deserts.
    Sandstone,
    /// Bands of terracotta with red sand floors: below badlands.
    Banded,
    /// Basalt, smooth basalt and tuff with magma in the floors.
    Volcanic,
    /// Packed and blue ice in the walls, frozen pools.
    Frozen,
}

impl Lining {
    /// Every lining, in the order of [`CaveCharacter::linings`].
    pub const ALL: [Self; 4] = [Self::Sandstone, Self::Banded, Self::Volcanic, Self::Frozen];
}

impl CaveCharacter {
    /// The character of `config` in a dimension from `min_y`, `None` where caves are off.
    pub fn new(config: &CavesConfig, seed: WorldSeed, min_y: i32) -> Option<Self> {
        config.enabled.then(|| Self {
            provinces: Provinces::new(&config.provinces, seed.derive("caves.provinces")),
            strength: crate::to_f32(config.provinces.strength),
            volume: crate::to_f32(config.volume),
            biome_factors: config.biomes.enabled.then(|| config.biomes.factors()),
            rooms: Shares::new(mix64(seed.derive("caves.rooms")), ROOM_NOISE),
            fill: Shares::new(mix64(seed.derive("caves.fill")), FILL_NOISE),
            districts: Shares::new(mix64(seed.derive("caves.districts")), DISTRICT_NOISE),
            springs: Shares::new(mix64(seed.derive("caves.springs")), SPRING_NOISE),
            ground: Ground::new(&config.ground, seed),
            relief: mix64(seed.derive("caves.relief")),
            min_y: crate::as_f32(min_y),
            lined: config.materials,
        })
    }

    /// Whether the cave biomes follow the provinces.
    pub fn has_biomes(&self) -> bool {
        self.biome_factors.is_some()
    }

    /// The modulation of Vanilla's caves at `(x, z)` and the cave biome below its province
    /// ([`CaveBiome::Surface`] where cave biomes do not follow the provinces).
    pub fn at(&self, model: &dyn WorldModel, x: i32, z: i32) -> (Modulation, CaveBiome) {
        let located = self.provinces.locate(model, x, z);
        let (mix, character, hash) = (located.mix, located.character, located.hash);
        let district = self.districts.sample(f64::from(x), 0.0, f64::from(z));
        let mut modulation = [0.0; 6];
        for c in Character::ALL {
            let w = mix.weight(c) * self.strength;
            if w <= 0.0 {
                continue;
            }
            let inside = self
                .districts
                .inside(district, DISTRICTS[c as usize], DISTRICT_CORE);
            for (k, (m, p)) in modulation.iter_mut().zip(PROFILES[c as usize]).enumerate() {
                let share = match k {
                    ROOMS => inside,
                    FILL => 1.0 - inside,
                    _ => 1.0,
                };
                *m += w * p * share;
            }
        }
        modulation[ROOMS] *= self.volume;
        modulation[FILL] = (modulation[FILL] / self.volume).min(1.0);
        let biome = self
            .biome_factors
            .map_or(CaveBiome::Surface, |f| biomes::draw(f, character, hash));
        (modulation, biome)
    }

    /// The cave level ([`crate::depth`]) at `(x, z)` below a province with cave biome `biome`,
    /// the ground at `height`: `level`, but lifted above the ground in the springs of sulfur
    /// provinces, so their sulfur caves come up to the daylight in a few ragged patches, as
    /// Vanilla's cave biomes do in places, with the grass and sand that grow there.
    pub fn level(&self, biome: CaveBiome, [x, z]: [i32; 2], height: f32, level: f32) -> f32 {
        if biome != CaveBiome::Sulfur {
            return level;
        }
        let spring = self.springs.sample(f64::from(x), 0.0, f64::from(z));
        let inside = self.springs.inside(spring, SPRING_SHARE, SPRING_CORE);
        if inside > 0.0 {
            level.max(height + SPRING_LIFT * inside)
        } else {
            level
        }
    }

    /// The shares of the provinces at `(x, z)` whose caves are lined with their own rock, by
    /// [`Lining`]; all `0` where the caves keep Vanilla's rock.
    pub fn linings(&self, model: &dyn WorldModel, x: i32, z: i32) -> [f32; 4] {
        if !self.lined {
            return [0.0; 4];
        }
        let located = self.provinces.locate(model, x, z);
        let sandstone = located.mix.weight(Character::Sandstone);
        [
            sandstone - located.banded,
            located.banded,
            located.mix.weight(Character::Volcanic),
            located.mix.weight(Character::Frozen),
        ]
    }

    /// Whether provinces line their caves with their own rock.
    pub fn lines(&self) -> bool {
        self.lined
    }

    /// Whether the provinces or the closed ground change Vanilla's caves at all.
    pub fn modulates(&self) -> bool {
        self.strength > 0.0 || self.ground.closes()
    }

    /// The closed ground over the caves.
    pub fn ground(&self) -> &Ground {
        &self.ground
    }

    /// How far inside the rooms `(x, y, z)` lies, as a density (negative: air), where rooms
    /// take `share` of the rock; `None` where there are none.
    #[inline]
    pub fn room(&self, [x, y, z]: [f64; 3], share: f32) -> Option<f32> {
        (share > MIN_SHARE)
            .then(|| (-self.rooms.above(x, y, z, share) * STEEPNESS).clamp(-1.0, 1.0))
    }

    /// How far inside the fill `(x, y, z)` lies, as a density (positive: rock), where the fill
    /// closes `share` of the rock; `None` where there is none.
    #[inline]
    pub fn fill(&self, [x, y, z]: [f64; 3], share: f32) -> Option<f32> {
        (share > MIN_SHARE).then(|| {
            (PILLAR + self.fill.above(x, y, z, share) * FILL_STEEPNESS).clamp(-1.0, FILL_MOST)
        })
    }

    /// What the walls of the entrances and the spaghetti gain at `(x, y, z)` where a province
    /// moves them by `offset`: the offset itself, from none of it to twice as much, and the
    /// relief on top. An even offset would only move a tunnel's walls, as straight as they are.
    #[inline]
    pub fn uneven(&self, at: [f64; 3], offset: f32) -> f32 {
        let [x, y, z] = at.map(|v| v / RELIEF_BLOCKS);
        let relief = (2.0 * crate::to_f32(gradient3(self.relief, x, y, z))).clamp(-1.0, 1.0);
        offset + relief * (offset.abs() + RELIEF)
    }

    /// The factor of the provinces' changes at block Y `y` below a ground at `height`: none
    /// near the ground and the floor, fully between.
    #[inline]
    pub fn fade(&self, y: f32, height: f32) -> Option<f32> {
        let below = height - ROOF_BLOCKS - y;
        let above = y - self.min_y - FLOOR_BLOCKS;
        let fade = (below.min(above) / FADE_BLOCKS).min(1.0);
        (fade > 0.0).then_some(fade)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A share of the volume lies above its threshold, and rooms keep off the ground.
    #[test]
    fn shares_hold_their_volume() {
        let shares = Shares::new(5, ROOM_NOISE);
        let t = shares.threshold(0.1);
        let mut above = 0;
        for i in 0..20_000 {
            let f = f64::from(i);
            if shares.above(f * 13.7, f * 0.37, f * -7.1, 0.1) > 0.0 {
                above += 1;
            }
        }
        assert!((1500..2500).contains(&above), "{above} above {t}");
        let character =
            CaveCharacter::new(&CavesConfig::default(), WorldSeed::new(1), -64).unwrap();
        assert!(character.fade(70.0, 80.0).is_none());
        assert!(character.fade(-62.0, 80.0).is_none());
        assert_eq!(character.fade(0.0, 80.0), Some(1.0));
        assert!(character.room([0.0, 0.0, 0.0], 0.5).is_some());
        assert!(character.room([0.0, 0.0, 0.0], 0.0).is_none());
    }

    /// What cuts the noise caves is about as shallow as they are, and what a district gives them
    /// comes and goes gradually: neither snaps their walls to planes of the host's cells.
    #[test]
    fn cuts_leave_no_plane_walls() {
        let character =
            CaveCharacter::new(&CavesConfig::default(), WorldSeed::new(1), -64).unwrap();
        let (mut fill, mut district) = (0.0_f32, 0.0_f32);
        for i in 0..20_000 {
            let (x, z) = (f64::from(i % 200 * 4), f64::from(i / 200 * 4));
            let rock = |x| character.fill([x, 20.0, z], 0.4).unwrap();
            fill = fill.max((rock(x + 4.0) - rock(x)).abs());
            let inside = |x| {
                let v = character.districts.sample(x, 0.0, z);
                character.districts.inside(v, 0.4, DISTRICT_CORE)
            };
            district = district.max((inside(x + 4.0) - inside(x)).abs());
        }
        assert!(fill < 0.4, "the fill rises by {fill} in 4 blocks");
        assert!(
            district < 0.25,
            "a district opens by {district} in 4 blocks"
        );
    }

    /// The relief bends the caves' walls every few blocks and as much out as in, without opening
    /// or closing them.
    #[test]
    fn walls_have_relief() {
        let character =
            CaveCharacter::new(&CavesConfig::default(), WorldSeed::new(1), -64).unwrap();
        for offset in [-0.02, 0.0, 0.1] {
            let values: Vec<f32> = (0..20_000)
                .map(|i| [i % 200 * 4, i % 7 * 8, i / 200 * 4])
                .map(|at| character.uneven(at.map(f64::from), offset) - offset)
                .collect();
            let most = offset.abs() + RELIEF;
            assert!(values.iter().all(|v| v.abs() <= most + 1e-6));
            let mean = values.iter().sum::<f32>() / 20_000.0;
            assert!(mean.abs() < 0.1 * most, "{mean} on average");
            // Over the width of a flat wall of 8 blocks.
            let bent = values
                .windows(3)
                .filter(|w| (w[2] - w[0]).abs() > 0.25 * most)
                .count();
            assert!(bent > 8_000, "{bent} of 20000 bent");
        }
    }

    /// Sulfur caves come up to the ground in a few springs; other cave biomes keep the level.
    #[test]
    fn sulfur_springs_reach_the_ground() {
        let character =
            CaveCharacter::new(&CavesConfig::default(), WorldSeed::new(1), -64).unwrap();
        let mut lifted = 0;
        for i in 0..10_000 {
            let at = [i % 100 * 16, i / 100 * 16];
            assert_eq!(character.level(CaveBiome::Lush, at, 80.0, 50.0), 50.0);
            if character.level(CaveBiome::Sulfur, at, 80.0, 50.0) > 80.0 + 0.2 * 128.0 {
                lifted += 1;
            }
        }
        assert!(
            (100..1000).contains(&lifted),
            "{lifted} of 10000 in springs"
        );
    }
}
