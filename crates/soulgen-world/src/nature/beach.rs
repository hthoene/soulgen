//! Beach life: driftwood lying on the sand, small rocks half sunk into it, tufts of dry grass
//! and dead bushes on the dunes and short grass and ferns on the back shore. Placed like the
//! forest floor (whole draws per chunk, a pure function of the seed), kept off the clearings
//! of rock features and out of structures; every block rests on the ground.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::hash::{self, mix64};

use super::BeachOptions;
use super::floor::top;
use crate::flora::blocks::block;
use crate::flora::shape::{DIRS, Rng, f};

/// How far a chunk's beach life reaches beyond the chunk.
pub(super) const REACH: i32 = 4;
/// How far it keeps from a clearing.
const MARGIN: i32 = 2;
/// The beaches; the last, stony shores, get driftwood and rocks only.
const BIOMES: [&str; 3] = ["beach", "snowy_beach", "stony_shore"];
/// Driftwood: logs, plain and bleached (stripped).
const DRIFTWOOD: [&str; 7] = [
    "oak_log",
    "spruce_log",
    "birch_log",
    "acacia_log",
    "stripped_oak_log",
    "stripped_spruce_log",
    "stripped_birch_log",
];
/// The rocks of beaches, with weights.
const ROCKS: [(&str, u32); 5] = [
    ("stone", 4),
    ("andesite", 3),
    ("cobblestone", 2),
    ("mossy_cobblestone", 1),
    ("tuff", 1),
];
/// Salts of the three kinds of draws.
const WOOD: u64 = 0x77;
const ROCK: u64 = 0x72;
const TUFT: u64 = 0x74;
/// The most draws of one kind per chunk.
const MAX_DRAWS: u32 = 4;

/// The beach life of a world.
#[derive(Debug)]
pub(super) struct Beach {
    seed: u64,
    counts: [(f64, u64); 3],
    /// Ids of [`BIOMES`].
    biomes: [u32; 3],
    /// Logs along X and Z of each kind of [`DRIFTWOOD`].
    logs: Vec<[BlockId; 2]>,
    /// Rocks, each as often as its weight.
    rocks: Vec<BlockId>,
    sand: BlockId,
    /// Short dry grass, tall dry grass, dead bush.
    dry: [BlockId; 3],
    /// Short grass, fern.
    green: [BlockId; 2],
    /// Y of the highest block of the sea's water.
    water_y: i32,
}

impl Beach {
    pub(super) fn new(
        options: &BeachOptions,
        resolver: &dyn Resolver,
        seed: u64,
        sea_level: i32,
    ) -> Result<Self> {
        let mut biomes = [0; BIOMES.len()];
        for (id, name) in biomes.iter_mut().zip(BIOMES) {
            *id = resolver.biome(&format!("minecraft:{name}"))?.0;
        }
        let logs = DRIFTWOOD
            .iter()
            .map(|name| {
                Ok([
                    block(resolver, name, "axis=x")?,
                    block(resolver, name, "axis=z")?,
                ])
            })
            .collect::<Result<_>>()?;
        let mut rocks = Vec::new();
        for (name, weight) in ROCKS {
            let rock = block(resolver, name, "")?;
            rocks.extend((0..weight).map(|_| rock));
        }
        Ok(Self {
            seed,
            counts: [
                (options.driftwood, WOOD),
                (options.rocks, ROCK),
                (options.tufts, TUFT),
            ],
            biomes,
            logs,
            rocks,
            sand: block(resolver, "sand", "")?,
            dry: [
                block(resolver, "short_dry_grass", "")?,
                block(resolver, "tall_dry_grass", "")?,
                block(resolver, "dead_bush", "")?,
            ],
            green: [
                block(resolver, "short_grass", "")?,
                block(resolver, "fern", "")?,
            ],
            water_y: sea_level - 1,
        })
    }

    /// Grows the beach life of chunk `(cx, cz)`.
    pub(super) fn grow(&self, c: &mut Canvas<'_, '_>, cx: i32, cz: i32) {
        let base = hash::at2(self.seed, cx, cz);
        for (count, salt) in self.counts {
            // `count` per chunk: whole draws, and one more with the fraction as its chance.
            for i in 0..MAX_DRAWS {
                let chance = count - f64::from(i);
                let h = mix64(base ^ (salt << 8) ^ u64::from(i));
                if chance <= 0.0 || hash::unit(mix64(h ^ 0xbea)) >= chance {
                    continue;
                }
                let x = cx * 16 + i32::try_from(h % 16).unwrap_or(0);
                let z = cz * 16 + i32::try_from((h >> 8) % 16).unwrap_or(0);
                if c.cleared(x, z, MARGIN + REACH) {
                    continue;
                }
                let Some((y, spot)) = top(c, x, z) else {
                    continue;
                };
                let Some(kind) = c
                    .biome(x, y + 1, z)
                    .and_then(|b| self.biomes.iter().position(|&id| id == b))
                else {
                    continue;
                };
                if y < self.water_y || spot == Spot::Rock {
                    continue;
                }
                let at = [x, y, z];
                match salt {
                    WOOD => {
                        c.grow_clear(|c| self.driftwood(c, at, kind, &mut Rng::new(h)));
                    }
                    ROCK => {
                        c.grow_clear(|c| self.rock(c, at, &mut Rng::new(h)));
                    }
                    _ if kind < 2 && y > self.water_y => self.tufts(c, at, kind, &mut Rng::new(h)),
                    _ => {}
                }
            }
        }
    }

    /// A log lying on the ground along X or Z, as far as the ground stays level under it (at
    /// least two blocks), now and then with a stub of a branch to one side.
    fn driftwood(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], kind: usize, rng: &mut Rng) {
        let along_x = rng.chance(0.5);
        let (dx, dz) = if along_x { (1, 0) } else { (0, 1) };
        let wood = if kind == 1 {
            // Snowy beaches: spruce.
            [1, 5][rng.below(2)]
        } else {
            rng.below(self.logs.len())
        };
        let Some(&[log_x, log_z]) = self.logs.get(wood) else {
            return;
        };
        let (log, side) = if along_x {
            (log_x, log_z)
        } else {
            (log_z, log_x)
        };
        let want = rng.int(2, REACH + 1);
        let len = (0..want)
            .take_while(|&i| lies_on(c, x + i * dx, y, z + i * dz))
            .count();
        let len = i32::try_from(len).unwrap_or(0);
        if len < 2 {
            return;
        }
        for i in 0..len {
            c.place(x + i * dx, y + 1, z + i * dz, log, Layer::Log);
        }
        if len >= 3 && rng.chance(0.4) {
            let i = rng.int(1, len - 2);
            let s = if rng.chance(0.5) { 1 } else { -1 };
            let (bx, bz) = (x + i * dx + s * dz, z + i * dz + s * dx);
            if lies_on(c, bx, y, bz) {
                c.place(bx, y + 1, bz, side, Layer::Log);
            }
        }
    }

    /// A small rock half sunk into the ground: one to four columns in a ragged clump, one or
    /// two blocks high.
    fn rock(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], rng: &mut Rng) {
        let n = rng.int(1, 4);
        let (mut px, mut pz) = (x, z);
        for k in 0..n {
            if k > 0 {
                let [dx, dz] = DIRS[rng.below(DIRS.len())];
                (px, pz) = (px + dx, pz + dz);
            }
            let Some((g, spot)) = c.ground(px, pz, y + 1, y - 1) else {
                continue;
            };
            if !spot.is_ground() {
                continue;
            }
            let pick = |rng: &mut Rng| self.rocks[rng.below(self.rocks.len())];
            c.place(px, g, pz, pick(rng), Layer::Rock);
            if k == 0 || rng.chance(0.35) {
                c.place(px, g + 1, pz, pick(rng), Layer::Rock);
            }
        }
    }

    /// A tuft of plants around `(x, z)` thinning out to its ragged edge: dry grass and dead
    /// bushes on sand (dead bushes only on snowy beaches), short grass and ferns on soil.
    fn tufts(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], kind: usize, rng: &mut Rng) {
        let radius = rng.range(1.2, 3.2);
        let r = REACH - 1;
        for dz in -r..=r {
            for dx in -r..=r {
                let edge = f(dx).hypot(f(dz)) / radius;
                let draw = hash::unit(hash::at2(self.seed ^ 0x7f7, x + dx, z + dz));
                if edge > 1.0 || draw > 0.7 * (1.1 - edge) {
                    continue;
                }
                let (px, pz) = (x + dx, z + dz);
                let Some((g, spot)) = c.ground(px, pz, y + 2, y - 2) else {
                    continue;
                };
                let plant = match spot {
                    Spot::Sand if c.get(px, g, pz) == Some(self.sand) => match (kind, draw) {
                        (1, _) => self.dry[2],
                        (_, d) if d < 0.12 => self.dry[2],
                        (_, d) if d < 0.3 => self.dry[1],
                        _ => self.dry[0],
                    },
                    Spot::Soil => self.green[usize::from(draw < 0.15)],
                    _ => continue,
                };
                if g > self.water_y {
                    c.place(px, g + 1, pz, plant, Layer::Decor);
                }
            }
        }
    }
}

/// Whether a log at `(x, y + 1, z)` would lie on the ground: its top is at `y` and the spot
/// above is free.
fn lies_on(c: &Canvas<'_, '_>, x: i32, y: i32, z: i32) -> bool {
    matches!(c.ground(x, z, y + 1, y - 1), Some((g, s)) if g == y && s.is_ground())
        && matches!(c.spot(x, y + 1, z), Spot::Air | Spot::Plant)
}
