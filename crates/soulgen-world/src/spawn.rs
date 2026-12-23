//! The spawn: where a new world's spawn search starts. SoulGen picks dry, fairly flat land out
//! of rivers near 0, 0, preferably a little inland and in a temperate climate, away from every
//! wonder but with one in view; the server then puts the spawn on a column of that area a
//! player can stand on.
//!
//! The server's search and the places it scatters joining players over take the top of a
//! column, crowns included. So the spawn prefers grassland and glades with hardly any tree
//! within the server's respawn radius and never lies under a tree known beforehand.
//! Candidates are chunk corners, the first column the server tries.
//!
//! Candidates lie on a grid around 0, 0 and are visited in rings outwards. Each has a penalty
//! (relief, height, coast, climate, trees) plus its distance, so a slightly better place farther away
//! loses to a good one nearby; the search stops once the distance alone exceeds the best score.

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::pipeline::SpawnFinder;

use crate::caves::Caves;
use crate::climate::{OPEN, lowland};
use crate::flora::Woods;
use crate::model::Model;
use crate::wonders::Wonders;

/// Blocks between candidates: whole chunks.
const STEP: i32 = 32;
/// Blocks from a candidate to the points around it its relief and rivers are measured at.
const REACH: i32 = 16;
/// The points around a candidate: four at [`REACH`], four diagonal at about the same distance.
const AROUND: [[i32; 2]; 8] = [
    [REACH, 0],
    [-REACH, 0],
    [0, REACH],
    [0, -REACH],
    [11, 11],
    [-11, 11],
    [11, -11],
    [-11, -11],
];
/// Blocks of distance one penalty point is worth.
const BLOCKS_PER_PENALTY: f64 = 512.0;
/// Blocks the ground lies at least above the water around a candidate.
const DRY_BLOCKS: f32 = 2.0;
/// Blocks above sea level from which a candidate counts as high (mountains, cold peaks).
const HIGH_BLOCKS: f64 = 40.0;
/// The temperate temperatures: Vanilla's two middle levels (plains, forests, taiga).
const TEMPERATE: (f64, f64) = (-0.45, 0.2);
/// Humidity of temperate land: without the wettest level (dark forest, jungle).
const HUMIDITY: (f64, f64) = (-1.0, 0.3);
/// Penalty per unit of temperature or humidity outside the temperate intervals.
const CLIMATE_WEIGHT: f64 = 8.0;
/// Continentalness from which land counts as inland (about 100 blocks from the coast).
const INLAND: f64 = -0.05;
/// Penalty per unit of continentalness below [`INLAND`]: right at the coast about one point.
const COAST_WEIGHT: f64 = 8.0;
/// Penalty of a biome whose trees are not known beforehand ([`lowland`]): more than any
/// distance and climate, a last resort.
const UNKNOWN_PENALTY: f64 = 64.0;
/// Penalty per point around a candidate that lies in another, wooded biome.
const EDGE_PENALTY: f64 = 1.0;
/// Penalty of the building ground of a structure: roofs are no open ground either.
const SITE_PENALTY: f64 = 2.0;
/// Blocks from the spawn within which trees count: the server's default respawn radius (10)
/// and a crown.
const TREE_REACH: i32 = 14;
/// Blocks from the spawn no tree stands within: its crown would cover the spawn itself.
const TREE_CLEARANCE: i32 = 7;
/// Penalty per tree within [`TREE_REACH`].
const TREE_PENALTY: f64 = 1.0;
/// The fields the first look at a candidate needs: without the ground, they are cheap.
const CLIMATE: FieldSet = FieldSet::of(&[
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
]);

soulgen_config::options! {
    /// The spawn: where players of a new world first appear. SoulGen picks dry, fairly
    /// flat, open land out of rivers near 0, 0; the server then puts the spawn on a block of
    /// that area a player can stand on.
    pub struct SpawnConfig {
        /// How far from 0, 0 the spawn may lie, in blocks. Without fitting land in reach the
        /// server searches around 0, 0 itself.
        pub max_distance_blocks: u32 = 4096, 256..=32768;
        /// How many blocks the ground may rise or fall within 16 blocks of the spawn.
        pub max_relief_blocks: u32 = 6, 1..=64;
        /// Whether the spawn prefers a temperate climate (plains, forests, taiga) to cold,
        /// hot or very wet land, even somewhat farther from 0, 0.
        pub temperate: bool = true;
    }
}

impl Section for SpawnConfig {
    const NAME: &'static str = "spawn";

    fn rules(&self, _: &mut Problems) {}
}

/// The spawn finder of a world model.
#[derive(Debug)]
pub(crate) struct ModelSpawn {
    model: Arc<Model>,
    config: SpawnConfig,
    wonders: Option<Arc<Wonders>>,
    caves: Option<Arc<Caves>>,
    woods: Option<Woods>,
}

impl ModelSpawn {
    pub(crate) fn new(
        model: Arc<Model>,
        config: SpawnConfig,
        wonders: Option<Arc<Wonders>>,
        caves: Option<Arc<Caves>>,
        woods: Option<Woods>,
    ) -> Self {
        Self {
            model,
            config,
            wonders,
            caves,
            woods,
        }
    }
}

impl SpawnFinder for ModelSpawn {
    fn find(&self) -> Option<[i32; 3]> {
        find(
            &*self.model,
            &self.config,
            self.wonders.as_deref(),
            self.caves.as_deref(),
            self.woods.as_ref(),
        )
    }
}

/// The block on the ground where the spawn search of `model` starts, `None` when no fitting
/// land lies within [`SpawnConfig::max_distance_blocks`]. With `wonders`, the spawn keeps their
/// spawn clearance and prefers a place with one in view; with `caves`, it keeps their spawn
/// clearance; with `woods`, it keeps off the trees that will grow.
pub fn find(
    model: &dyn WorldModel,
    config: &SpawnConfig,
    wonders: Option<&Wonders>,
    caves: Option<&Caves>,
    woods: Option<&Woods>,
) -> Option<[i32; 3]> {
    let rings = i32::try_from(config.max_distance_blocks).unwrap_or(i32::MAX) / STEP;
    let max_distance = f64::from(config.max_distance_blocks);
    let mut best: Option<(f64, [i32; 3])> = None;
    for ring in 0..=rings {
        let nearest = f64::from(ring * STEP);
        if best.is_some_and(|(score, _)| nearest / BLOCKS_PER_PENALTY >= score) {
            break;
        }
        for [i, j] in ring_cells(ring) {
            let (x, z) = (i * STEP, j * STEP);
            let distance = f64::from(x).hypot(f64::from(z));
            if distance > max_distance {
                continue;
            }
            let limit = best.map_or(f64::INFINITY, |(b, _)| b - distance / BLOCKS_PER_PENALTY);
            let Some((penalty, y)) = penalty(model, config, woods, [x, z], limit) else {
                continue;
            };
            let Some(view) = wonders.map_or(Some(0.0), |w| w.spawn(x, z)) else {
                continue;
            };
            if caves.is_some_and(|c| !c.spawn(x, z)) {
                continue;
            }
            let penalty = penalty + view;
            let score = penalty + distance / BLOCKS_PER_PENALTY;
            if best.is_none_or(|(b, _)| score < b) {
                best = Some((score, [x, y, z]));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// The cells of the ring `ring` cells around 0, 0 (Chebyshev distance), as `[i, j]`.
fn ring_cells(ring: i32) -> impl Iterator<Item = [i32; 2]> {
    (-ring..=ring).flat_map(move |j| {
        let edge = j.abs() == ring;
        (-ring..=ring)
            .filter(move |i| edge || i.abs() == ring)
            .map(move |i| [i, j])
    })
}

/// The penalty of the column at `(x, z)` and its ground's Y, `None` when no spawn may be
/// there (under or next to water, in or near a river, too steep or under a tree) or its
/// penalty reaches `limit`.
fn penalty(
    model: &dyn WorldModel,
    config: &SpawnConfig,
    woods: Option<&Woods>,
    [x, z]: [i32; 2],
    limit: f64,
) -> Option<(f64, i32)> {
    let mut first = [ColumnSample::default()];
    model.sample(&[[x, z]], CLIMATE, &mut first);
    let climate = &first[0].climate;
    let coast = (INLAND - f64::from(climate.continentalness)).max(0.0);
    let mut penalty = COAST_WEIGHT * coast;
    if config.temperate {
        penalty += CLIMATE_WEIGHT
            * (outside(climate.temperature, TEMPERATE) + outside(climate.humidity, HUMIDITY));
    }
    let biome = lowland(climate);
    if let Some(biome) = biome {
        if let Some(woods) = woods {
            if woods.may_stand_near(biome, (x, z), TREE_CLEARANCE) {
                return None;
            }
            let trees = woods.trees_near(biome, (x, z), TREE_REACH);
            penalty += trees.map(|_| TREE_PENALTY).sum::<f64>();
        }
    } else {
        penalty += UNKNOWN_PENALTY;
    }
    if penalty >= limit {
        return None;
    }
    let centre = model.column(x, z);
    if !dry(&centre) {
        return None;
    }
    let height = f64::from(centre.height);
    let above_sea = height - f64::from(model.sea_level());
    penalty += (above_sea - HIGH_BLOCKS).max(0.0) / 20.0;
    if penalty >= limit {
        return None;
    }
    let mut around = [ColumnSample::default(); AROUND.len()];
    let positions = AROUND.map(|[dx, dz]| [x + dx, z + dz]);
    model.sample(&positions, FieldSet::ALL, &mut around);
    if !around.iter().all(dry) {
        return None;
    }
    let (low, high) = around
        .iter()
        .fold((centre.height, centre.height), |(lo, hi), c| {
            (lo.min(c.height), hi.max(c.height))
        });
    let max_relief = f64::from(config.max_relief_blocks);
    let relief = f64::from(high - low);
    if relief > max_relief {
        return None;
    }
    penalty += relief / max_relief;
    // Trees are counted in the biome of the centre: other woods reaching in hold unknown ones.
    for c in &around {
        let other = lowland(&c.climate);
        if other != biome && other.is_none_or(|b| b >= OPEN) {
            penalty += EDGE_PENALTY;
        }
    }
    if around.iter().any(|c| c.site > 0.0) {
        penalty += SITE_PENALTY;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "ground heights lie within the world's height"
    )]
    let y = height.round() as i32;
    Some((penalty, y))
}

/// Whether a column is dry land well above its water and out of rivers.
fn dry(c: &ColumnSample) -> bool {
    c.river <= 0.0 && c.height >= c.water_level + DRY_BLOCKS
}

/// How far `v` lies outside `[lo, hi]`.
fn outside(v: f32, (lo, hi): (f64, f64)) -> f64 {
    let v = f64::from(v);
    (lo - v).max(v - hi).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flora::{self, TreesConfig};
    use soulgen_config::Config;
    use soulgen_core::headless::Names;
    use soulgen_core::seed::WorldSeed;

    #[test]
    fn rings_visit_every_cell_once() {
        let mut cells: Vec<[i32; 2]> = (0..=3).flat_map(ring_cells).collect();
        assert_eq!(cells.len(), 49);
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), 49);
    }

    /// Every seed gets a dry, fairly flat spawn near 0, 0 with no tree over it and hardly any
    /// within the respawn radius.
    #[test]
    fn spawn_lies_on_dry_flat_open_ground() {
        let config = SpawnConfig::default();
        for seed in [0, 1, 42, -7_331, -2_022_051_715] {
            let world = WorldSeed::new(seed);
            let model = Model::new(&Config::default(), world).unwrap();
            let trees = TreesConfig::default();
            let (_, woods) = flora::build(&trees, world, &Names::default(), None, None)
                .unwrap()
                .unwrap();
            let [x, y, z] = find(&model, &config, None, None, Some(&woods))
                .unwrap_or_else(|| panic!("seed {seed}: no spawn"));
            let c = model.column(x, z);
            assert!(dry(&c), "seed {seed}: {x} {y} {z} is wet");
            assert!(
                y > model.sea_level(),
                "seed {seed}: {x} {y} {z} below sea level"
            );
            let biome = lowland(&c.climate)
                .unwrap_or_else(|| panic!("seed {seed}: {x} {y} {z} has unknown trees"));
            assert!(
                !woods.may_stand_near(biome, (x, z), TREE_CLEARANCE),
                "seed {seed}: {x} {y} {z} is under a tree"
            );
            let trees = woods.trees_near(biome, (x, z), TREE_REACH).count();
            assert!(
                trees <= 1,
                "seed {seed}: {x} {y} {z} has {trees} trees around"
            );
        }
    }
}
