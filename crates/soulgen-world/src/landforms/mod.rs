//! Landforms: the shapes of land (plains, hills, mountains, plateaus, mesas, canyons,
//! escarpments, dune seas and the exaggerated tower karst, great peaks and tepuis) as modules of
//! the [`Landform`] role, blended by weight into the ground height.
//!
//! Each landform says from the climate where it belongs (its weight) and what it adds to the
//! continents' base height there (its shape). Weights follow the inputs Vanilla's biome table
//! chooses from, so the ground fits the biome above it: mountains where erosion is low, rising
//! highest where the ridges input peaks (jagged, frozen and stony peaks); mesas and canyons
//! where it is hot (badlands, wooded badlands); plains where erosion is high. Landform regions
//! are therefore as large as the climate's; [`LandformsConfig::scale`] sizes the shapes inside
//! them.
//!
//! A few landforms stand on the others instead of mixing with them (tepuis): they raise the
//! blended ground, so they rise out of hills and plains alike. Their weight is their presence,
//! `0..=1`, and their height is how many blocks they raise the ground.
//!
//! Adding a landform: a file implementing [`Landform`] with its options table and a `build`
//! function, one field in [`LandformsConfig`] and one line in [`REGISTRY`]. Nothing else
//! changes.
//!
//! Not here: the large-scale height and coasts (continents), river valleys (hydrology),
//! overhangs and arches (3D terrain), the block-level detail of cliff faces
//! ([`crate::terrain::Faces`]).

mod canyons;
mod dunes;
mod escarpments;
mod great_peaks;
mod hills;
mod karst;
mod mesas;
mod mountains;
mod plains;
mod plateaus;
mod tepuis;

use soulgen_config::{Problems, Section};
use soulgen_core::role::{ColumnContext, Landform};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{Fractal, FractalParams, Warp};

use crate::terrain::CliffFacesOptions;

pub use canyons::CanyonsOptions;
pub use dunes::DunesOptions;
pub use escarpments::EscarpmentsOptions;
pub use great_peaks::GreatPeaksOptions;
pub use hills::HillsOptions;
pub use karst::KarstOptions;
pub use mesas::MesasOptions;
pub use mountains::MountainsOptions;
pub use plains::PlainsOptions;
pub use plateaus::PlateausOptions;
pub use tepuis::TepuisOptions;

/// Every built-in landform, in the order of their indices in the landform field.
const REGISTRY: [Factory; 11] = [
    plains::build,
    hills::build,
    mountains::build,
    plateaus::build,
    mesas::build,
    canyons::build,
    karst::build,
    great_peaks::build,
    escarpments::build,
    tepuis::build,
    dunes::build,
];

/// Blocks below [`LandformsConfig::max_height`] where the soft cap starts.
const HEADROOM_BLOCKS: f32 = 80.0;

soulgen_config::options! {
    /// Landforms: the shapes of land and how they merge. Where each one grows follows the
    /// climate (erosion, ridges, temperature, humidity), so the ground fits the biome above it.
    pub struct LandformsConfig {
        /// Horizontal size of every landform's shapes (hills, ranges, mesas, canyons, towers),
        /// as a factor: 2 makes them twice as wide. Where landforms grow follows the climate.
        pub scale: f64 = 1.0, 0.25..=4.0;
        /// Height of every landform's shapes, as a factor: 0.5 halves every hill and mountain,
        /// 1.5 exaggerates them.
        pub relief: f64 = 1.0, 0.0..=2.0;
        /// How softly neighbouring landforms merge: 0 gives the narrowest transitions, 1 the
        /// widest and gentlest.
        pub blend: f64 = 0.35, 0.0..=1.0;
        /// Highest ground Y. Shapes reaching above 80 blocks below it are compressed softly, so
        /// peaks round off under it instead of being cut flat.
        pub max_height: i32 = 300, 160..=316;
        /// Plains: wide, gently rolling lowland where erosion is high; the uneven sea floor.
        pub plains: PlainsOptions = PlainsOptions::default();
        /// Hills: rolling hill country between plains and mountains.
        pub hills: HillsOptions = HillsOptions::default();
        /// Mountains: ridged ranges where erosion is low, highest where the ridges input peaks.
        pub mountains: MountainsOptions = MountainsOptions::default();
        /// Plateaus: tablelands with flat tops and cliff edges, in steps.
        pub plateaus: PlateausOptions = PlateausOptions::default();
        /// Mesas: terraced buttes and mesas of hot, dry land (badlands).
        pub mesas: MesasOptions = MesasOptions::default();
        /// Canyons: raised land cut by deep, winding gorges with stepped walls, in warm, dry land.
        pub canyons: CanyonsOptions = CanyonsOptions::default();
        /// Tower karst: an exaggerated form of steep limestone towers rising out of warm, humid
        /// lowland (jungle).
        pub karst: KarstOptions = KarstOptions::default();
        /// Great peaks: an exaggerated form of the highest mountains, far inland where erosion
        /// is lowest and the ridges input peaks.
        pub great_peaks: GreatPeaksOptions = GreatPeaksOptions::default();
        /// Escarpments: long cliff steps where plains meet hill country, the land rising gently
        /// behind each scarp.
        pub escarpments: EscarpmentsOptions = EscarpmentsOptions::default();
        /// Tepuis: an exaggerated form of table mountains, sheer-walled and flat-topped,
        /// standing alone over the hills and plains of warm land (jungles, savannas).
        pub tepuis: TepuisOptions = TepuisOptions::default();
        /// Dune seas: long sand dunes with steep slip faces, aligned by the wind, in the
        /// flat land of hot, dry deserts.
        pub dunes: DunesOptions = DunesOptions::default();
        /// Cliff faces: the rock of every landform's steep walls broken up into buttresses,
        /// gullies, ledges and slumps, with ledge paths down some of them.
        pub cliff_faces: CliffFacesOptions = CliffFacesOptions::default();
    }
}

impl Section for LandformsConfig {
    const NAME: &'static str = "landforms";

    fn rules(&self, problems: &mut Problems) {
        let enabled = [
            self.plains.enabled,
            self.hills.enabled,
            self.mountains.enabled,
            self.plateaus.enabled,
            self.mesas.enabled,
            self.canyons.enabled,
            self.karst.enabled,
            self.great_peaks.enabled,
            self.escarpments.enabled,
            self.tepuis.enabled,
            self.dunes.enabled,
        ];
        if !enabled.contains(&true) {
            problems.push(
                Self::NAME,
                "every landform is disabled; enable at least one",
            );
        }
    }
}

/// The landforms of a world and how they blend: immutable, shared by every thread.
#[derive(Debug)]
pub struct Landforms {
    members: Vec<Member>,
    relief: f32,
    blend: f32,
    max_height: f32,
}

impl Landforms {
    /// The enabled landforms of `config` for the world with `seed`.
    pub fn new(config: &LandformsConfig, seed: WorldSeed) -> Self {
        let build = Build {
            seed,
            scale: config.scale,
        };
        Self {
            members: REGISTRY
                .iter()
                .filter_map(|factory| factory(config, &build))
                .collect(),
            relief: crate::to_f32(config.relief),
            blend: crate::to_f32(config.blend),
            max_height: crate::as_f32(config.max_height),
        }
    }

    /// The name of landform `index` (`None` past the last).
    pub fn name(&self, index: u16) -> Option<&str> {
        self.members
            .get(usize::from(index))
            .map(|m| m.landform.name())
    }

    /// The ground height at `at`: the continents' base height plus the landforms' shapes
    /// blended by weight, raised by the standing landforms, softly capped under the highest
    /// ground; and the index of the landform with the largest weight, or of the standing
    /// landform that raised the ground most.
    pub fn ground(&self, at: &ColumnContext) -> (f32, u16) {
        let (mut total, mut shape, mut strongest, mut dominant) = (0.0, 0.0, 0.0, 0);
        for (index, member) in self.members.iter().enumerate() {
            if member.stands {
                continue;
            }
            let weight = member.landform.weight(at).max(0.0) * member.share;
            if weight <= 0.0 {
                continue;
            }
            // Raising weights to the fourth power narrows the band where two landforms mix.
            let squared = weight * weight;
            let weight = squared * squared * (1.0 - self.blend) + weight * self.blend;
            total += weight;
            shape += weight * member.landform.height(at);
            if weight > strongest {
                strongest = weight;
                dominant = u16::try_from(index).unwrap_or(u16::MAX);
            }
        }
        let shape = if total > 0.0 { shape / total } else { 0.0 };
        let mut raised = 0.0;
        for (index, member) in self.members.iter().enumerate() {
            if !member.stands || member.landform.weight(at) * member.share <= 0.0 {
                continue;
            }
            let rise = member.landform.height(at) * self.relief;
            if rise > raised {
                raised = rise;
                if rise >= 1.0 {
                    dominant = u16::try_from(index).unwrap_or(u16::MAX);
                }
            }
        }
        let ground = at.continent.base_height + shape * self.relief + raised;
        (soft_cap(ground, self.max_height), dominant)
    }
}

/// A landform's factory: the landform built from its options, `None` if it is disabled.
type Factory = fn(&LandformsConfig, &Build) -> Option<Member>;

/// One landform of a world with its share.
#[derive(Debug)]
struct Member {
    landform: Box<dyn Landform>,
    /// Factor on the landform's weight.
    share: f32,
    /// Whether it stands on the blended landforms instead of mixing with them.
    stands: bool,
}

impl Member {
    /// The member made by `make` if `enabled` and its `share` is above 0.
    fn new<L: Landform + 'static>(
        enabled: bool,
        share: f64,
        make: impl FnOnce() -> L,
    ) -> Option<Self> {
        (enabled && share > 0.0).then(|| Self {
            landform: Box::new(make()),
            share: crate::to_f32(share),
            stands: false,
        })
    }

    /// The standing member made by `make` if `enabled` (see the module documentation).
    fn standing<L: Landform + 'static>(enabled: bool, make: impl FnOnce() -> L) -> Option<Self> {
        Self::new(enabled, 1.0, make).map(|member| Self {
            stands: true,
            ..member
        })
    }
}

/// What a landform's factory needs besides its options.
#[derive(Debug, Clone, Copy)]
struct Build {
    seed: WorldSeed,
    /// [`LandformsConfig::scale`].
    scale: f64,
}

impl Build {
    /// Fractal noise of the landform part `name` with `octaves` and features about
    /// `size_blocks` apart (before the scale).
    fn fractal(&self, name: &str, octaves: u8, size_blocks: f64) -> Fractal {
        Fractal::new(self.seed.derive(name), self.params(octaves, size_blocks))
    }

    /// A warp of the landform part `name` bending shapes of `size_blocks` by up to `amount`
    /// of their size.
    fn warp(&self, name: &str, size_blocks: f64, amount: f64) -> Warp {
        Warp::new(
            self.seed.derive(name),
            self.params(3, size_blocks),
            amount * size_blocks * self.scale,
        )
    }

    /// `size_blocks` after the scale.
    fn blocks(&self, size_blocks: f64) -> f64 {
        size_blocks * self.scale
    }

    fn params(&self, octaves: u8, size_blocks: f64) -> FractalParams {
        FractalParams {
            octaves,
            frequency: 1.0 / self.blocks(size_blocks),
            ..FractalParams::default()
        }
    }
}

/// The climate of a column as landforms weigh it, with Vanilla's level borders in mind
/// (erosion levels E0–E6, peaks and valleys, temperature and humidity levels).
#[derive(Debug, Clone, Copy)]
struct Site {
    temperature: f64,
    humidity: f64,
    erosion: f64,
    /// Vanilla's peaks and valleys from the ridges input, `-1..=1`: above `0.7` peaks, above
    /// `0.2` high, below `-0.85` valleys.
    peaks: f64,
    /// How far inland, `0..=1`: 0 at the coast and at sea, 1 well inland.
    inland: f64,
    /// Whether the column is land rather than coast or sea, `0..=1`: rises over the first
    /// quarter of [`Site::inland`]. Landforms other than plains grow only on land.
    land: f64,
}

/// Vanilla's erosion level borders: E0 below `EROSION[0]`, E1 below `EROSION[1]`, ...
const EROSION: [f64; 6] = [-0.78, -0.375, -0.2225, 0.05, 0.45, 0.55];
/// Vanilla's lowest temperature of the hot level (deserts, badlands).
const HOT: f64 = 0.55;
/// Vanilla's lowest temperature of the warm level (jungles, savannas).
const WARM: f64 = 0.2;
/// Vanilla's lowest humidity of the humid levels.
const HUMID: f64 = 0.1;

impl Site {
    fn of(at: &ColumnContext) -> Self {
        let climate = at.climate;
        let ridges = f64::from(climate.ridges);
        let inland = ((f64::from(at.continent.continentalness) + 0.11) / 0.4).clamp(0.0, 1.0);
        Self {
            temperature: f64::from(climate.temperature),
            humidity: f64::from(climate.humidity),
            erosion: f64::from(climate.erosion),
            peaks: 1.0 - (3.0 * ridges.abs() - 2.0).abs(),
            inland,
            land: smoothstep(0.0, 0.25, inland),
        }
    }
}

/// 0 below `edge0`, 1 above `edge1`, smooth between.
fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 above `edge`, 0 below, smooth within `soft` of it.
fn above(v: f64, edge: f64, soft: f64) -> f64 {
    smoothstep(edge - soft, edge + soft, v)
}

/// 1 below `edge`, 0 above, smooth within `soft` of it.
fn below(v: f64, edge: f64, soft: f64) -> f64 {
    1.0 - above(v, edge, soft)
}

/// 1 between `low` and `high`, 0 outside, smooth within `soft` of either.
fn between(v: f64, low: f64, high: f64, soft: f64) -> f64 {
    above(v, low, soft) * below(v, high, soft)
}

/// A fractal sum stretched to about `-1..=1` (sums rarely leave `-0.5..=0.5`).
fn stretched(fractal: &Fractal, x: f64, z: f64) -> f64 {
    (fractal.sample2(x, z) * 2.0).clamp(-1.0, 1.0)
}

/// Stairs of about `step` height over the slope `v`: flat treads and steep risers in the last
/// `riser` part of each step, as in layered rock eroded unevenly. The steps differ in height
/// in the rhythm of `phase` (see [`uneven`]).
fn terrace(v: f64, step: f64, riser: f64, phase: f64) -> f64 {
    let t = v / step;
    let floor = t.floor();
    uneven(floor + smoothstep(1.0 - riser, 1.0, t - floor), phase) * step
}

/// How much [`uneven`] moves a step's edge, in steps: under `1 / UNEVEN_RATE`, so it stays
/// monotonic.
const UNEVEN: f64 = 0.3;
/// The rhythm of [`uneven`], radians per step: no whole share of a turn, so the heights of
/// neighbouring steps never repeat in a regular pattern.
const UNEVEN_RATE: f64 = 2.4;

/// `steps`, a height counted in steps of equal height, bent so the steps differ in height
/// (about half to one and a half steps) in a rhythm `phase` (radians; slow noise) shifts from
/// place to place: monotonic, flat treads stay flat and 0 stays 0.
fn uneven(steps: f64, phase: f64) -> f64 {
    steps + UNEVEN * ((UNEVEN_RATE * steps + phase).sin() - phase.sin())
}

/// The phase of [`uneven`] from the slow noise `rhythm` at `(x, z)`, radians.
fn rhythm(rhythm: &Fractal, x: f64, z: f64) -> f64 {
    std::f64::consts::PI * stretched(rhythm, x, z)
}

/// `ground` compressed softly into the [`HEADROOM_BLOCKS`] under `max`: unchanged below them,
/// approaching `max` above.
fn soft_cap(ground: f32, max: f32) -> f32 {
    let knee = max - HEADROOM_BLOCKS;
    let over = ground - knee;
    if over <= 0.0 {
        return ground;
    }
    knee + HEADROOM_BLOCKS * over / (over + HEADROOM_BLOCKS)
}

#[cfg(test)]
mod tests {
    use soulgen_config::{Options, Schema};
    use soulgen_core::field::ClimateSample;
    use soulgen_core::role::ContinentSample;

    use super::*;

    const SEED: WorldSeed = WorldSeed::new(77);

    fn column(x: f64, z: f64, erosion: f32, temperature: f32) -> ColumnContext {
        ColumnContext {
            x,
            z,
            continent: ContinentSample {
                continentalness: 0.5,
                base_height: 90.0,
                coast_distance: 2000.0,
                cell: [0, 0],
            },
            climate: ClimateSample {
                temperature,
                humidity: 0.0,
                continentalness: 0.5,
                erosion,
                ridges: 0.6,
            },
        }
    }

    #[test]
    fn every_landform_is_built_with_its_name_and_index() {
        let landforms = Landforms::new(&LandformsConfig::default(), SEED);
        let names: Vec<&str> = (0..).map_while(|i| landforms.name(i)).collect();
        assert_eq!(
            names,
            [
                "plains",
                "hills",
                "mountains",
                "plateaus",
                "mesas",
                "canyons",
                "karst",
                "great_peaks",
                "escarpments",
                "tepuis",
                "dunes"
            ]
        );
        let config = LandformsConfig {
            hills: HillsOptions {
                enabled: false,
                ..HillsOptions::default()
            },
            ..LandformsConfig::default()
        };
        assert_eq!(Landforms::new(&config, SEED).name(1), Some("mountains"));
    }

    #[test]
    fn climate_chooses_the_landform_and_ground_is_deterministic() {
        let landforms = Landforms::new(&LandformsConfig::default(), SEED);
        let at = |x: f64, erosion, temperature| column(x, 40.0, erosion, temperature);
        assert_eq!(landforms.ground(&at(0.0, 0.8, 0.0)).1, 0, "plains");
        let rugged = landforms.ground(&at(0.0, -0.6, -0.3)).1;
        assert!(
            matches!(rugged, 2 | 3),
            "mountains or plateaus, not {rugged}"
        );
        assert_eq!(landforms.ground(&at(0.0, -0.3, 0.9)).1, 4, "mesas");
        for x in [-5000.0, 17.5, 90_000.0] {
            let column = at(x, -0.5, 0.1);
            assert_eq!(landforms.ground(&column), landforms.ground(&column));
            let other = Landforms::new(&LandformsConfig::default(), SEED);
            assert_eq!(landforms.ground(&column), other.ground(&column));
        }
    }

    #[test]
    fn ground_stays_under_the_highest_ground() {
        let config = LandformsConfig {
            relief: 2.0,
            max_height: 200,
            ..LandformsConfig::default()
        };
        let landforms = Landforms::new(&config, SEED);
        for i in 0..2000 {
            let x = f64::from(i) * 13.0;
            let (ground, _) = landforms.ground(&column(x, -x / 3.0, -0.95, -0.5));
            assert!(ground < 200.0, "{ground} at {x}");
        }
        assert_eq!(soft_cap(100.0, 200.0), 100.0);
        assert!(soft_cap(1e6, 200.0) <= 200.0);
    }

    #[test]
    fn tepuis_stand_on_the_land_and_only_raise_it() {
        let without = LandformsConfig {
            tepuis: TepuisOptions {
                enabled: false,
                ..TepuisOptions::default()
            },
            ..LandformsConfig::default()
        };
        let (with, without) = (
            Landforms::new(&LandformsConfig::default(), SEED),
            Landforms::new(&without, SEED),
        );
        let mut raised = 0;
        for i in 0..20_000 {
            let at = column(f64::from(i) * 7.0, f64::from(i % 97) * 11.0, 0.2, 0.35);
            let ((high, landform), (low, _)) = (with.ground(&at), without.ground(&at));
            assert!(high >= low, "{high} < {low} at {}", at.x);
            if high > low + 24.0 {
                assert_eq!(with.name(landform), Some("tepuis"));
                raised += 1;
            }
        }
        assert!(raised > 100, "{raised}");
    }

    #[test]
    fn options_are_validated_with_their_paths() {
        let mut config = LandformsConfig::default();
        let mut problems = Problems::new();
        config.check(LandformsConfig::NAME, &mut problems);
        config.rules(&mut problems);
        assert!(problems.is_empty());

        config.scale = 9.0;
        config.mountains.height_blocks = 900.0;
        let mut problems = Problems::new();
        config.check(LandformsConfig::NAME, &mut problems);
        let message = problems.into_result().unwrap_err().to_string();
        assert!(message.contains("landforms.scale"), "{message}");
        assert!(
            message.contains("landforms.mountains.height_blocks"),
            "{message}"
        );

        let schema = Schema::new().section::<LandformsConfig>();
        let landforms = Landforms::new(&LandformsConfig::default(), SEED);
        let mut file = String::new();
        for name in (0..).map_while(|i| landforms.name(i)) {
            file.push_str("[landforms.");
            file.push_str(name);
            file.push_str("]\nenabled = false\n");
        }
        let error = schema.load("test.toml", &file).unwrap_err().to_string();
        assert!(error.contains("every landform is disabled"), "{error}");
    }
}
