//! The ore exposure guard: a share of each ore's blocks with a face to air turns back into the
//! stone or deepslate around it, so SoulGen's larger, drier caves and steeper relief lay bare no
//! more ore than Vanilla's (`docs/design/caves.md`, section 6: exposed ores at most 1.2 times
//! Vanilla's). Ore inside the rock is never touched, so every ore stays as common to mine.
//!
//! It runs after every other hook of the populate step and writes its own chunk only; whether
//! a block turns comes from the seed and its position, so chunks agree along their borders.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::tree::STRUCTURE_MARGIN;
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use super::Ore;

soulgen_config::options! {
    /// Exposed ores: the share of each ore's blocks with a face to air (caves, overhangs) that
    /// turns back into stone or deepslate, so ores lie no more open than in Vanilla. 0 keeps
    /// every exposed ore, 1 hides all of them; ore inside the rock always stays, so no ore
    /// disappears. The defaults bring the high ores, which SoulGen's mountains and dry upper
    /// caves lay bare most, back to Vanilla's exposure.
    pub struct ExposedOptions {
        /// Coal ore.
        pub coal: f64 = 0.35, 0.0..=1.0;
        /// Copper ore.
        pub copper: f64 = 0.3, 0.0..=1.0;
        /// Iron ore.
        pub iron: f64 = 0.1, 0.0..=1.0;
        /// Gold ore.
        pub gold: f64 = 0.15, 0.0..=1.0;
        /// Redstone ore.
        pub redstone: f64 = 0.05, 0.0..=1.0;
        /// Lapis lazuli ore.
        pub lapis: f64 = 0.05, 0.0..=1.0;
        /// Diamond ore (the caverns also hide every diamond they lay bare,
        /// `caves.hide_exposed_diamonds`).
        pub diamond: f64 = 0.0, 0.0..=1.0;
        /// Emerald ore.
        pub emerald: f64 = 0.1, 0.0..=1.0;
    }
}

impl ExposedOptions {
    /// The share of `ore` hidden.
    fn share(&self, ore: Ore) -> f64 {
        match ore {
            Ore::Coal => self.coal,
            Ore::Copper => self.copper,
            Ore::Iron => self.iron,
            Ore::Gold => self.gold,
            Ore::Redstone => self.redstone,
            Ore::Lapis => self.lapis,
            Ore::Diamond => self.diamond,
            Ore::Emerald => self.emerald,
        }
    }
}

/// The six neighbours of a block.
const FACES: [[i32; 3]; 6] = [
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [1, 0, 0],
    [-1, 0, 0],
];

/// One guarded ore block: what it turns into and the share that does.
#[derive(Debug, Clone, Copy)]
struct Guarded {
    ore: BlockId,
    rock: BlockId,
    share: f64,
}

/// The populate hook of the guard.
#[derive(Debug)]
pub(crate) struct ExposedOres {
    /// The guarded ores, at most one entry per block.
    ores: Vec<Guarded>,
    /// Two ranges of block ids, each its lowest id and span, that hold every id of
    /// [`Self::ores`] split at the widest gap between them (the copper ores lie far from the
    /// others): the fast, branch-free test of a block, which cave air falls through.
    ranges: [(u32, u32); 2],
    air: [BlockId; 2],
    seed: u64,
}

impl ExposedOres {
    /// The guard of `options`; `None` when it hides nothing.
    pub(crate) fn new(
        options: &ExposedOptions,
        seed: u64,
        resolver: &dyn Resolver,
    ) -> soulgen_core::Result<Option<Self>> {
        let stone = resolver.block("minecraft:stone")?;
        let deepslate = resolver.block("minecraft:deepslate[axis=y]")?;
        let mut ores = Vec::new();
        for ore in Ore::ALL {
            let share = options.share(ore);
            if share <= 0.0 {
                continue;
            }
            let name = ore.block();
            for (prefix, rock) in [("", stone), ("deepslate_", deepslate)] {
                let ore = resolver.block(&format!("minecraft:{prefix}{name}"))?;
                ores.push(Guarded { ore, rock, share });
            }
        }
        if ores.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            ranges: ranges(ores.iter().map(|g| g.ore.0).collect()),
            ores,
            air: [
                resolver.block("minecraft:air")?,
                resolver.block("minecraft:cave_air")?,
            ],
            seed,
        }))
    }

    /// Whether `id` may be a guarded ore.
    #[inline(always)]
    const fn maybe(&self, id: u32) -> bool {
        let [a, b] = self.ranges;
        (id.wrapping_sub(a.0) <= a.1) | (id.wrapping_sub(b.0) <= b.1)
    }

    fn guarded(&self, id: u32) -> Option<Guarded> {
        self.ores.iter().find(|g| g.ore.0 == id).copied()
    }
}

impl Hook for ExposedOres {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let w = chunk.width();
        let r = i32::try_from(chunk.radius).unwrap_or(0);
        let c0 = 16 * usize::try_from(chunk.radius).unwrap_or(0);
        let (ax, az) = ((chunk.pos.x - r) * 16, (chunk.pos.z - r) * 16);
        let height = usize::try_from(chunk.height).unwrap_or(0);
        for layer in 0..height {
            let y = chunk.min_y + i32::try_from(layer).unwrap_or(0);
            for lz in c0..c0 + 16 {
                let row = (layer * w + lz) * w + c0;
                let Some(ids) = chunk.blocks.get(row..row + 16) else {
                    continue;
                };
                // Most rows hold no ore: one pass without branches finds them.
                if !ids.iter().fold(false, |any, &id| any | self.maybe(id)) {
                    continue;
                }
                for lx in c0..c0 + 16 {
                    let id = chunk.blocks[row + lx - c0];
                    let Some(g) = self.maybe(id).then(|| self.guarded(id)).flatten() else {
                        continue;
                    };
                    let (x, z) = (ax + to_i32(lx), az + to_i32(lz));
                    if self.hides(chunk, g.share, [x, y, z], (lx, lz)) {
                        chunk.set(lx, y, lz, g.rock);
                    }
                }
            }
        }
    }
}

impl ExposedOres {
    /// Whether the ore at `p` (area position `local`) turns to rock: exposed, picked by its
    /// share, and not in or near a structure.
    fn hides(&self, chunk: &ChunkData<'_>, share: f64, p: [i32; 3], local: (usize, usize)) -> bool {
        let [x, y, z] = p;
        let pick = hash::unit(mix64(
            self.seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
        ));
        if pick >= share {
            return false;
        }
        let exposed = FACES.iter().any(|d| {
            let nx = usize::try_from(to_i32(local.0) + d[0]).ok();
            let nz = usize::try_from(to_i32(local.1) + d[2]).ok();
            nx.zip(nz)
                .and_then(|(nx, nz)| chunk.get(nx, y + d[1], nz))
                .is_some_and(|n| self.air.contains(&n))
        });
        exposed && !in_structure(chunk, x, y, z)
    }
}

/// Two ranges (lowest id, span) holding every one of `ids`, split at their widest gap.
fn ranges(mut ids: Vec<u32>) -> [(u32, u32); 2] {
    ids.sort_unstable();
    let (lo, hi) = (ids.first().copied(), ids.last().copied());
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return [(1, 0), (1, 0)];
    };
    let cut = ids
        .windows(2)
        .max_by_key(|p| p[1] - p[0])
        .map_or([hi, hi], |p| [p[0], p[1]]);
    [(lo, cut[0] - lo), (cut[1], hi - cut[1])]
}

fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// Whether `(x, y, z)` lies in a structure piece or within [`STRUCTURE_MARGIN`] of one.
fn in_structure(chunk: &ChunkData<'_>, x: i32, y: i32, z: i32) -> bool {
    let m = STRUCTURE_MARGIN;
    chunk.structures.iter().any(|s| {
        (s.min[0] - m..=s.max[0] + m).contains(&x)
            && (s.min[1] - m..=s.max[1] + m).contains(&y)
            && (s.min[2] - m..=s.max[2] + m).contains(&z)
    })
}
