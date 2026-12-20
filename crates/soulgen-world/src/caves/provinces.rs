//! Cave provinces (`docs/design/caves.md`, section 3.1, R1): regions of 1.5–3 km with one
//! underground character each.
//!
//! A jittered cell map: each cell of `scale_blocks` holds one province centre anywhere in its
//! middle, and a column belongs to the nearest centre. The column is looked up through a
//! domain warp of several octaves, so borders wander and fray instead of running straight. A
//! province draws its character from the surface above its centre (landform and climate) by
//! the configured weights, and in a seeded share of provinces from the weights alone (a karst
//! under a forest, a cavern country under plains). Near a border the provinces' characters
//! blend over `blend_blocks`.

use soulgen_config::Problems;
use soulgen_core::cache::Cache;
use soulgen_core::cave::{Character, ProvinceMix};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_noise::hash::{self, at2, mix64};
use soulgen_noise::{FractalParams, Warp};

/// The fields a province's character needs: climate and landform.
pub(super) const CLIMATE: FieldSet = FieldSet::of(&[
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Landform,
]);
/// Province characters cached: a few generation fronts' worth.
const CACHE: usize = 256;
/// The part of a cell its centre keeps off the cell's edges on each side: provinces range from
/// about 0.75 to 1.5 cells across.
const JITTER_MARGIN: f64 = 0.1;
/// The warp's amplitude as a share of the cell size, and its octaves: from the province's own
/// size down to lobes of a few dozen blocks.
const WARP: (f64, u8) = (0.3, 6);
/// Salts of a province's draws.
const POS_X: u64 = 0x9a0c;
const POS_Z: u64 = 0x9a0d;
const PICK: u64 = 0x91c4;
const RANDOM: u64 = 0x7a4d;
const BANDED: u64 = 0xba4d;
/// The share of sandstone provinces with banded terracotta walls.
const BANDED_SHARE: f64 = 0.4;

/// Erosion below which land is Vanilla's mountain zone.
const MOUNTAIN_EROSION: f32 = -0.375;
/// Continentalness below which the coast and the sea begin.
const COAST: f32 = -0.11;

soulgen_config::options! {
    /// Cave provinces: regions of one underground character each.
    pub struct ProvincesOptions {
        /// Blocks per cell of the province map: provinces are about 0.75 to 1.5 of it across.
        pub scale_blocks: i32 = 2048, 256..=16384;
        /// Width of the band over which neighbouring provinces blend, in blocks.
        pub blend_blocks: i32 = 200, 1..=2048;
        /// How far the provinces move the caves away from Vanilla's mix: 0 not at all, 1 fully.
        pub strength: f64 = 1.0, 0.0..=1.0;
        /// Share of provinces whose character ignores the surface above.
        pub randomness: f64 = 0.3, 0.0..=1.0;
        /// Weight of labyrinths: winding passages, many junctions; under hills and forests.
        pub labyrinth: f64 = 1.0, 0.0..=10.0;
        /// Weight of cavern countries: big rooms; under mountains and plateaus.
        pub caverns: f64 = 1.0, 0.0..=10.0;
        /// Weight of karst: stacked galleries, dripstone; under karst and humid inland.
        pub karst: f64 = 1.0, 0.0..=10.0;
        /// Weight of drowned provinces: a water table; under swamps and low coasts.
        pub drowned: f64 = 1.0, 0.0..=10.0;
        /// Weight of volcanic provinces: lava lakes, basalt; under hot mountains.
        pub volcanic: f64 = 1.0, 0.0..=10.0;
        /// Weight of frozen provinces: ice caves; under snowy land.
        pub frozen: f64 = 1.0, 0.0..=10.0;
        /// Weight of sandstone provinces: dry banded walls; under deserts and badlands.
        pub sandstone: f64 = 1.0, 0.0..=10.0;
        /// Weight of quiet rock: few caves; about a sixth of the land.
        pub quiet: f64 = 1.0, 0.0..=10.0;
    }
}

impl ProvincesOptions {
    /// The configured weight of each character, by [`Character::ALL`].
    fn weights(&self) -> [f64; 8] {
        [
            self.labyrinth,
            self.caverns,
            self.karst,
            self.drowned,
            self.volcanic,
            self.frozen,
            self.sandstone,
            self.quiet,
        ]
    }

    pub(super) fn rules(&self, at: &str, problems: &mut Problems) {
        if self.weights().iter().all(|w| *w <= 0.0) {
            problems.push(at, "at least one character needs a weight above 0");
        }
    }
}

/// The provinces at a column ([`Provinces::locate`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Located {
    /// The provinces, blended.
    pub(super) mix: ProvinceMix,
    /// The character of the province the column belongs to.
    pub(super) character: Character,
    /// A hash of its cell, from which it draws what else it holds (its cave biome).
    pub(super) hash: u64,
    /// The share of sandstone provinces whose walls are banded terracotta, as the badlands'.
    pub(super) banded: f32,
}

/// The province map of a world.
#[derive(Debug)]
pub(super) struct Provinces {
    seed: u64,
    scale: f64,
    blend: f64,
    strength: f32,
    randomness: f64,
    weights: [f64; 8],
    warp: Warp,
    cache: Cache<(i32, i32), Character>,
}

impl Provinces {
    pub(super) fn new(options: &ProvincesOptions, seed: u64) -> Self {
        let scale = f64::from(options.scale_blocks);
        let params = FractalParams {
            octaves: WARP.1,
            frequency: 1.0 / scale,
            ..FractalParams::default()
        };
        Self {
            seed,
            scale,
            blend: f64::from(options.blend_blocks),
            strength: crate::to_f32(options.strength),
            randomness: options.randomness,
            weights: options.weights(),
            warp: Warp::new(mix64(seed ^ 0x3a2f), params, WARP.0 * scale),
            cache: Cache::new(CACHE),
        }
    }

    /// The provinces at `(x, z)`, blended.
    pub(super) fn mix(&self, model: &dyn WorldModel, x: i32, z: i32) -> ProvinceMix {
        self.locate(model, x, z).mix
    }

    /// The provinces at `(x, z)`, blended, and the one it belongs to.
    pub(super) fn locate(&self, model: &dyn WorldModel, x: i32, z: i32) -> Located {
        let (wx, wz) = self.warp.warp2(f64::from(x), f64::from(z));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "province cells of block coordinates fit an i32"
        )]
        let (cx, cz) = (
            (wx / self.scale).floor() as i32,
            (wz / self.scale).floor() as i32,
        );
        let mut near = [((0, 0), f64::INFINITY); 9];
        for (i, (dx, dz)) in (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)))
            .enumerate()
        {
            let cell = (cx + dx, cz + dz);
            let (px, pz) = self.centre(cell);
            near[i] = (cell, (px - wx).hypot(pz - wz));
        }
        let (own, nearest) =
            near.iter().fold(
                ((cx, cz), f64::INFINITY),
                |a, n| if n.1 < a.1 { *n } else { a },
            );
        let mut weights = [0.0_f32; 8];
        let mut banded = 0.0;
        let mut total = 0.0;
        for (cell, d) in near {
            // Shares fall from the nearest centre's across the band where two are about as near.
            let t = 1.0 - (d - nearest) / self.blend;
            if t <= 0.0 {
                continue;
            }
            let share = t * t * (3.0 - 2.0 * t);
            let character = self.character(model, cell);
            weights[character as usize] += crate::to_f32(share);
            if character == Character::Sandstone
                && hash::unit(mix64(at2(self.seed, cell.0, cell.1) ^ BANDED)) < BANDED_SHARE
            {
                banded += share;
            }
            total += share;
        }
        let total = crate::to_f32(total);
        for w in &mut weights {
            *w /= total;
        }
        Located {
            mix: ProvinceMix {
                weights,
                strength: self.strength,
            },
            character: self.character(model, own),
            hash: at2(self.seed, own.0, own.1),
            banded: crate::to_f32(banded) / total,
        }
    }

    /// The centre of province cell `(cx, cz)` in warped coordinates.
    fn centre(&self, (cx, cz): (i32, i32)) -> (f64, f64) {
        let h = at2(self.seed, cx, cz);
        let jitter =
            |salt: u64| JITTER_MARGIN + (1.0 - 2.0 * JITTER_MARGIN) * hash::unit(mix64(h ^ salt));
        (
            (f64::from(cx) + jitter(POS_X)) * self.scale,
            (f64::from(cz) + jitter(POS_Z)) * self.scale,
        )
    }

    /// The character of province cell `cell`: drawn from the surface above its centre.
    fn character(&self, model: &dyn WorldModel, cell: (i32, i32)) -> Character {
        *self.cache.get_or_compute(cell, || {
            let h = at2(self.seed, cell.0, cell.1);
            let (px, pz) = self.centre(cell);
            // The centre lies in warped coordinates; the surface there is close enough.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "block coordinates of the world"
            )]
            let at = [px.round() as i32, pz.round() as i32];
            let mut sample = [ColumnSample::default()];
            model.sample(&[at], CLIMATE, &mut sample);
            let landform = model.landform_name(sample[0].landform);
            let random = hash::unit(mix64(h ^ RANDOM)) < self.randomness;
            let fits = if random {
                [1.0; 8]
            } else {
                surface_fit(&sample[0], landform)
            };
            let chances: Vec<f64> = fits
                .iter()
                .zip(self.weights)
                .map(|(fit, weight)| fit * weight)
                .collect();
            pick(&chances, hash::unit(mix64(h ^ PICK)))
                .map_or(Character::Quiet, |i| Character::ALL[i])
        })
    }
}

/// How well each character fits under `column` on landform `landform`, by
/// [`Character::ALL`]. Quiet rock fits everywhere alike, so it takes about a sixth of the land.
fn surface_fit(column: &ColumnSample, landform: Option<&str>) -> [f64; 8] {
    let c = &column.climate;
    let is = |names: &[&str]| landform.is_some_and(|l| names.contains(&l));
    let high = is(&["mountains", "great_peaks", "plateaus", "tepuis", "mesas"])
        || c.erosion < MOUNTAIN_EROSION;
    let warm = c.temperature > 0.2;
    let dry = c.humidity < -0.1;
    let labyrinth =
        0.4 + if is(&["hills", "escarpments"]) {
            0.6
        } else {
            0.0
        } + if c.humidity > 0.0 { 0.3 } else { 0.0 };
    let caverns = if high { 1.2 } else { 0.3 };
    let karst = if is(&["karst"]) {
        2.0
    } else if c.humidity > 0.1 && c.continentalness > 0.3 {
        0.6
    } else {
        0.1
    };
    let drowned = if c.continentalness < COAST || (c.humidity > 0.3 && c.erosion > 0.45) {
        1.2
    } else {
        0.1
    };
    let volcanic = if warm && high { 1.0 } else { 0.05 };
    let frozen = if c.temperature < -0.45 { 2.0 } else { 0.0 };
    let sandstone = if is(&["dunes", "mesas", "canyons"]) || (c.temperature > 0.55 && dry) {
        2.0
    } else {
        0.0
    };
    [
        labyrinth, caverns, karst, drowned, volcanic, frozen, sandstone, 0.45,
    ]
}

/// The index drawn from `chances` by `draw` in `[0, 1)`, `None` if all are 0.
pub(super) fn pick(chances: &[f64], draw: f64) -> Option<usize> {
    let total: f64 = chances.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut left = draw * total;
    for (i, c) in chances.iter().enumerate() {
        if left < *c {
            return Some(i);
        }
        left -= c;
    }
    chances.iter().rposition(|c| *c > 0.0)
}
