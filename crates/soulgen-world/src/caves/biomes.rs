//! The underground climate (`docs/design/caves.md`, R2, C20, C22, C25): the cave biomes form
//! large coherent regions that follow the provinces instead of scattered patches.
//!
//! Vanilla's biome table chooses the lush, dripstone, sulfur and ice caves where the `depth`
//! input lies between 0.2 and 0.9 and the climate inputs fall into each one's box; elsewhere in
//! that band the surface biome continues down. Each province draws one cave biome (or none)
//! from its character: lush caves below drowned land, dripstone below karst, ice caves below
//! frozen land. Sulfur caves lie below volcanic land in ragged patches between its basalt, tuff
//! and magma ([`SULFUR_PATCHES`]), not below whole provinces. Below the cave level, in the band where the
//! table chooses cave biomes, the inputs of a province with a cave biome move into that biome's
//! box, so the whole band below the province is that biome; in a province without one the
//! depth input skips the band, so the surface biome continues down as it does there today.
//! Above the band, near the ground and below it nothing changes: the surface biomes, the deep
//! dark (where erosion is low, as in Vanilla) and with it the ancient cities stay as they are,
//! and so does what the aquifers read (their deep dark check at depths beyond 0.9).

use soulgen_core::cave::Character;
use soulgen_core::density::Role;
use soulgen_noise::hash::{self, mix64};

use super::provinces::pick;

/// The depth input from which a province's cave biome takes over: just above the band where
/// the table chooses cave biomes (from 0.2), so the band is the province's alone.
const TOP: f32 = 0.08;
/// The depth input where the table chooses cave biomes.
const CAVES: f32 = 0.2;
/// The depth input where the table's cave biomes end.
const BOTTOM: f32 = 0.9;
/// Where the surface biomes' depth (1.0) takes over from the cave biomes' again.
const SURFACE_AGAIN: f32 = 0.95;
/// The depth input of a province without a cave biome in the band: nearer the surface biomes
/// (0) than any cave biome (0.2 and more), so the surface biome continues down.
const SKIPPED: f32 = 0.05;
/// Blocks below the ground the underground climate keeps off: the ground and what lies on it
/// keep their biome even where the cave level lies close below it. Only where the table puts
/// a cave biome on the ground anyway (the rare spots where the cave level lies above it) is it
/// the province's, so its grass, sand and clay lie in it as in Vanilla.
pub(crate) const GROUND_BLOCKS: f32 = 8.0;
/// Salt of a province's cave biome draw.
const DRAW: u64 = 0xcb10;

/// A cave biome of the band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaveBiome {
    /// None: the surface biome continues down.
    Surface,
    /// Lush caves: humidity at 0.7 and above.
    Lush,
    /// Dripstone caves: continentalness at 0.8 and above, below lush caves' humidity.
    Dripstone,
    /// Sulfur caves: coast to mid-inland continentalness, flat erosion, low weirdness.
    Sulfur,
    /// Ice caves: below frozen seas (temperature at -0.8 and below, ocean continentalness, high
    /// weirdness).
    Ice,
}

impl CaveBiome {
    /// Every cave biome of the band, by index.
    pub const ALL: [Self; 5] = [
        Self::Surface,
        Self::Lush,
        Self::Dripstone,
        Self::Sulfur,
        Self::Ice,
    ];

    /// Its index in [`Self::ALL`], as the lattice stores it.
    pub fn index(self) -> f32 {
        f32::from(self as u8)
    }

    /// The cave biome of index `v` (stored as a lattice value).
    pub fn from_index(v: f32) -> Self {
        #[expect(clippy::cast_possible_truncation, reason = "a small index")]
        let i = v.round() as i32;
        usize::try_from(i)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .unwrap_or(Self::Surface)
    }
}

/// The chance of each cave biome (lush, dripstone, sulfur, ice) below a province of each
/// character, by [`Character::ALL`]; the rest keeps the surface biome. Tuned so each cave
/// biome holds about its Vanilla share of the world's volume.
const CHANCES: [[f64; 4]; 8] = [
    // Labyrinth: under hills and forests.
    [0.12, 0.1, 0.0, 0.0],
    // Cavern country: under mountains and plateaus.
    [0.06, 0.2, 0.0, 0.0],
    // Karst: dripstone everywhere.
    [0.03, 0.6, 0.0, 0.0],
    // Drowned: lush below swamps, lake districts and low coasts.
    [0.4, 0.0, 0.0, 0.0],
    // Volcanic: sulfur caves in patches ([`SULFUR_PATCHES`]), never a whole province's.
    [0.0, 0.0, 0.0, 0.0],
    // Frozen: ice caves.
    [0.0, 0.08, 0.0, 0.11],
    // Sandstone: dry.
    [0.0, 0.1, 0.0, 0.0],
    // Quiet rock: plain stone.
    [0.0, 0.0, 0.0, 0.0],
];

soulgen_config::options! {
    /// Cave biomes: the share of provinces with lush, dripstone, sulfur and ice caves below
    /// them, as a factor on each one's tuned chance (1 holds about Vanilla's share of each).
    pub struct CaveBiomesOptions {
        /// Whether cave biomes follow the provinces; off, they lie where the surface's climate
        /// puts them, as in Vanilla.
        pub enabled: bool = true;
        /// Lush caves: below drowned land, some labyrinths and cavern countries.
        pub lush: f64 = 1.0, 0.0..=4.0;
        /// Dripstone caves: below karst, some cavern countries and labyrinths.
        pub dripstone: f64 = 1.0, 0.0..=4.0;
        /// Sulfur caves: patches below volcanic land (1: about a quarter of its underground).
        pub sulfur: f64 = 1.0, 0.0..=4.0;
        /// Ice caves: below frozen land.
        pub ice: f64 = 1.0, 0.0..=4.0;
    }
}

/// The share of a volcanic province's underground its sulfur-cave patches cover at a factor of
/// 1 (`docs/design/caves.md`, decision 762: about 20–30 %); the rest keeps its volcanic rock.
const SULFUR_PATCHES: f64 = 0.25;

/// The share of a volcanic province's underground in sulfur-cave patches, by `factors`.
pub(crate) fn sulfur_patches(factors: [f64; 4]) -> f32 {
    crate::to_f32((SULFUR_PATCHES * factors[2]).clamp(0.0, 1.0))
}

/// The cave biome below a province of `character` whose cell hashes to `hash`, with the
/// configured factors on the chances of lush, dripstone, sulfur and ice caves.
pub(crate) fn draw(factors: [f64; 4], character: Character, hash: u64) -> CaveBiome {
    let row = CHANCES[character as usize];
    let mut chances = [0.0; 5];
    let mut rest = 1.0;
    for (i, (c, f)) in row.iter().zip(factors).enumerate() {
        chances[i + 1] = c * f;
        rest -= chances[i + 1];
    }
    chances[0] = rest.max(0.0);
    pick(&chances, hash::unit(mix64(hash ^ DRAW))).map_or(CaveBiome::Surface, |i| CaveBiome::ALL[i])
}

impl CaveBiomesOptions {
    /// The factors on the chances of lush, dripstone, sulfur and ice caves.
    pub(crate) fn factors(&self) -> [f64; 4] {
        [self.lush, self.dripstone, self.sulfur, self.ice]
    }
}

/// The value of biome input `role` (`value` at the surface) at a depth input of `depth` in a
/// province with cave biome `biome`, `below` blocks under the ground.
#[inline]
pub fn input(role: Role, value: f32, depth: f32, below: f32, biome: CaveBiome) -> f32 {
    if !(TOP..SURFACE_AGAIN).contains(&depth)
        || (below < GROUND_BLOCKS
            && (biome == CaveBiome::Surface || !(CAVES..BOTTOM).contains(&depth)))
    {
        return value;
    }
    if biome == CaveBiome::Surface {
        return match role {
            // Past the band at once: nearer the surface biomes' depths than any cave biome's.
            Role::Depth if depth < BOTTOM => SKIPPED,
            Role::Depth => depth + (SURFACE_AGAIN - BOTTOM),
            _ => value,
        };
    }
    if depth >= BOTTOM {
        return value;
    }
    // Inside each box with a margin, so the table's float rounding never lands on its edge.
    match (role, biome) {
        (Role::Humidity, CaveBiome::Lush) => value.max(0.75),
        (Role::Humidity, _) => value.min(0.65),
        (Role::Continentalness, CaveBiome::Dripstone) => value.max(0.85),
        (Role::Continentalness, CaveBiome::Sulfur) => value.clamp(-0.15, 0.5),
        (Role::Continentalness, CaveBiome::Ice) => value.min(-0.25),
        (Role::Erosion, CaveBiome::Sulfur) => value.max(0.5),
        (Role::Ridges, CaveBiome::Sulfur) => -0.95,
        (Role::Ridges, CaveBiome::Ice) => value.abs().max(0.55),
        (Role::Temperature, CaveBiome::Ice) => value.min(-0.85),
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band below the ground takes the province's cave biome; the ground, the depths above
    /// the band and below it keep their inputs.
    #[test]
    fn only_the_band_changes() {
        let lush = |role, value, depth, below| input(role, value, depth, below, CaveBiome::Lush);
        assert_eq!(lush(Role::Humidity, 0.1, 0.5, 60.0), 0.75);
        assert_eq!(
            lush(Role::Humidity, 0.1, 0.5, 4.0),
            0.75,
            "a cave biome on the ground"
        );
        assert_eq!(lush(Role::Humidity, 0.1, 0.15, 4.0), 0.1);
        assert_eq!(
            input(Role::Depth, 0.5, 0.5, 4.0, CaveBiome::Surface),
            0.5,
            "the table's own cave biome on the ground"
        );
        assert_eq!(lush(Role::Humidity, 0.1, 0.02, 60.0), 0.1);
        assert_eq!(lush(Role::Humidity, 0.1, 1.2, 60.0), 0.1);
        assert_eq!(lush(Role::Depth, 0.5, 0.5, 60.0), 0.5);
        let plain = |role, value, depth| input(role, value, depth, 60.0, CaveBiome::Surface);
        assert_eq!(plain(Role::Depth, 0.5, 0.5), SKIPPED);
        assert!(plain(Role::Depth, 0.92, 0.92) >= SURFACE_AGAIN);
        assert_eq!(plain(Role::Depth, 1.2, 1.2), 1.2);
        assert_eq!(plain(Role::Humidity, 0.9, 0.5), 0.9);
        assert_eq!(
            input(Role::Ridges, -0.7, 0.5, 60.0, CaveBiome::Ice),
            0.7,
            "the magnitude stays, the sign turns"
        );
    }

    /// Every character's chances leave room for the surface biome, and quiet rock has none.
    #[test]
    fn chances_sum_below_one() {
        for row in CHANCES {
            assert!(row.iter().sum::<f64>() <= 1.0);
        }
        let factors = CaveBiomesOptions::default().factors();
        for h in 0..64 {
            assert_eq!(
                draw(factors, Character::Quiet, mix64(h)),
                CaveBiome::Surface
            );
        }
    }
}
