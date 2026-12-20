//! Underground water (`docs/design/caves.md`, C9–C11 and section 6, "Water"): fills the pools
//! of the cave plan's caverns with still water and seals them.
//!
//! - **Fill**: every block of a cavern's pool ([`CavernShape::pool`], all but lava) that the
//!   density left open turns to water.
//! - **Seal**: open blocks beside or below the water that are not pool themselves turn to rock,
//!   so no water runs out, no sheet spreads and no water reaches a cave below.
//! - **Steps**: where a pool meets a lower one (a river's reaches), a few columns of the lower
//!   one get a small fall: flowing water at the upper level, falling water down to the lower.
//! - **Falls** ([`CavernShape::falls`]): a source set into the roof above a pool and a column
//!   of falling water one block wide down to it.
//! - **Beds and shores**: gravel, sand and clay on the bed and the floor around the water.
//!
//! It runs in the surface step after the carvers, so Vanilla's features later see the water
//! (dripleaf and clay in lush caves, waterlogged lichen). Whether a block is pool is a pure
//! function of the cavern's shape, so chunks agree along their borders: each writes only its
//! own blocks but looks at the pools one column beyond them.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::cave::Fall;
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

mod seal;
#[cfg(test)]
mod tests;

pub(crate) use seal::SpillSeal;

use crate::caves::{CavePlan, Sited};
use crate::flora::blocks::block;

/// Columns of the pool grid along each side: the chunk and one beyond.
const SIDE: usize = 18;
/// The four sides.
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// The share of a step's columns that get a fall.
const STEP_FALLS: f64 = 0.3;
/// The lowest roof a fall pours from, in blocks above the water.
const FALL_MIN: i32 = 4;
/// The highest.
const FALL_MAX: i32 = 80;
/// Salts.
const BED: u64 = 0xbed0;
const SHORE: u64 = 0x5401;
const STEP: u64 = 0x57e9;

/// The blocks it reads and writes.
#[derive(Debug)]
struct Blocks {
    air: BlockId,
    cave_air: BlockId,
    water: BlockId,
    /// Water flowing one block from its source, and falling water.
    flowing: BlockId,
    falling: BlockId,
    stone: BlockId,
    sand: BlockId,
    gravel: BlockId,
    clay: BlockId,
    /// Rock a seal may copy and a bed or shore may replace.
    rock: Vec<BlockId>,
}

impl Blocks {
    fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(r, name, properties);
        let mut rock = Vec::new();
        for (name, properties) in [
            ("stone", ""),
            ("deepslate", "axis=y"),
            ("tuff", ""),
            ("granite", ""),
            ("diorite", ""),
            ("andesite", ""),
            ("dirt", ""),
        ] {
            rock.push(b(name, properties)?);
        }
        Ok(Self {
            air: b("air", "")?,
            cave_air: b("cave_air", "")?,
            water: b("water", "level=0")?,
            flowing: b("water", "level=1")?,
            falling: b("water", "level=8")?,
            stone: b("stone", "")?,
            sand: b("sand", "")?,
            gravel: b("gravel", "")?,
            clay: b("clay", "")?,
            rock,
        })
    }

    fn open(&self, b: Option<BlockId>) -> bool {
        b == Some(self.air) || b == Some(self.cave_air)
    }

    fn rock(&self, b: Option<BlockId>) -> bool {
        b.is_some_and(|b| self.rock.contains(&b))
    }
}

/// The pools around a chunk: per column of the grid the lowest water Y and the surface.
struct Pools([Option<(i32, i32)>; SIDE * SIDE]);

impl Pools {
    /// The pool at `(x, z)` of the chunk (`-1..=16`).
    fn at(&self, x: i32, z: i32) -> Option<(i32, i32)> {
        let i = usize::try_from((z + 1) * 18 + x + 1).ok()?;
        if !(-1..=16).contains(&x) || !(-1..=16).contains(&z) {
            return None;
        }
        self.0.get(i).copied().flatten()
    }

    /// Whether `(x, y, z)` of the chunk is a block of a pool.
    fn pooled(&self, x: i32, y: i32, z: i32) -> bool {
        self.at(x, z).is_some_and(|(b, l)| (b..=l).contains(&y))
    }
}

/// The surface hook of the underground water.
#[derive(Debug)]
struct CaveWater {
    plan: Arc<CavePlan>,
    model: Arc<dyn WorldModel>,
    water: Water,
}

/// What fills and seals the pools of a chunk.
#[derive(Debug)]
struct Water {
    blocks: Blocks,
    seed: u64,
}

thread_local! {
    /// The caverns near the chunk in hand and their falls, kept for the life of the thread.
    static NEAR: RefCell<(Vec<Sited>, Vec<Fall>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

impl Hook for CaveWater {
    fn step(&self) -> Step {
        Step::Surface
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.width() != 16 {
            return;
        }
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        NEAR.with_borrow_mut(|(near, falls)| {
            near.clear();
            self.plan.caves_in(
                self.model.as_ref(),
                [x0 - 1, z0 - 1, x0 + 16, z0 + 16],
                near,
            );
            self.water.pour(chunk, near, falls);
        });
    }
}

impl Water {
    /// Fills and seals the chunk's part of the pools of the caverns `near` it (`falls`: a
    /// buffer).
    fn pour(&self, chunk: &mut ChunkData<'_>, near: &[Sited], falls: &mut Vec<Fall>) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let mut pools = Pools([None; SIDE * SIDE]);
        let mut any = false;
        for (i, cell) in pools.0.iter_mut().enumerate() {
            let (x, z) = (x0 - 1 + as_i32(i % SIDE), z0 - 1 + as_i32(i / SIDE));
            *cell = near.iter().filter(|s| !s.shape.lava()).find_map(|s| {
                let (b, l) = s.shape.pool(f64::from(x), f64::from(z))?;
                let (b, l) = (whole(f64::from(b).ceil()), whole(f64::from(l).floor()));
                (b <= l).then_some((b, l))
            });
            any |= cell.is_some();
        }
        if !any {
            return;
        }
        falls.clear();
        for s in near.iter().filter(|s| !s.shape.lava()) {
            s.shape.falls(falls);
        }
        self.fill(chunk, &pools);
        self.seal(chunk, &pools);
        self.beds(chunk, &pools);
        self.steps(chunk, &pools);
        for f in falls.iter() {
            self.fall(chunk, &pools, f.x - x0, f.z - z0);
        }
    }

    /// Water in the open blocks of the chunk's pools.
    fn fill(&self, chunk: &mut ChunkData<'_>, pools: &Pools) {
        for (x, z) in own() {
            let Some((low, level)) = pools.at(x, z) else {
                continue;
            };
            let (ux, uz) = (to_usize(x), to_usize(z));
            for y in low..=level {
                if self.blocks.open(chunk.get(ux, y, uz)) {
                    chunk.set(ux, y, uz, self.blocks.water);
                }
            }
        }
    }

    /// Rock in the chunk's open blocks beside or below a block of a pool.
    fn seal(&self, chunk: &mut ChunkData<'_>, pools: &Pools) {
        for (x, z) in own() {
            let mut range: Option<(i32, i32)> = None;
            for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                if let Some((b, l)) = pools.at(x + dx, z + dz) {
                    range = Some(range.map_or((b - 1, l), |(lo, hi)| (lo.min(b - 1), hi.max(l))));
                }
            }
            let Some((lo, hi)) = range else {
                continue;
            };
            let (ux, uz) = (to_usize(x), to_usize(z));
            for y in lo..=hi {
                if pools.pooled(x, y, z) || !self.blocks.open(chunk.get(ux, y, uz)) {
                    continue;
                }
                let wet = pools.pooled(x, y + 1, z)
                    || SIDES
                        .iter()
                        .any(|&(dx, dz)| pools.pooled(x + dx, y, z + dz));
                if wet {
                    let rock = self.rock_near(chunk, x, y, z);
                    chunk.set(ux, y, uz, rock);
                }
            }
        }
    }

    /// The rock next to `(x, y, z)` of the chunk (below first), or stone.
    fn rock_near(&self, chunk: &ChunkData<'_>, x: i32, y: i32, z: i32) -> BlockId {
        [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)]
            .iter()
            .find_map(|&(dx, dy, dz)| {
                let (nx, nz) = (x + dx, z + dz);
                if !(0..16).contains(&nx) || !(0..16).contains(&nz) {
                    return None;
                }
                chunk
                    .get(to_usize(nx), y + dy, to_usize(nz))
                    .filter(|b| self.blocks.rock.contains(b))
            })
            .unwrap_or(self.blocks.stone)
    }

    /// Gravel, sand and clay on the beds of the chunk's pools and on the floor beside them.
    fn beds(&self, chunk: &mut ChunkData<'_>, pools: &Pools) {
        for (x, z) in own() {
            let (ux, uz) = (to_usize(x), to_usize(z));
            let (y, salt) = if let Some((low, _)) = pools.at(x, z) {
                (low - 1, BED)
            } else {
                // A shore: the floor beside a pool, up to a few blocks above its water.
                let Some(level) = SIDES
                    .iter()
                    .filter_map(|&(dx, dz)| pools.at(x + dx, z + dz).map(|(_, l)| l))
                    .max()
                else {
                    continue;
                };
                let Some(y) = (level - 1..=level + 3).rev().find(|&y| {
                    self.blocks.rock(chunk.get(ux, y, uz))
                        && self.blocks.open(chunk.get(ux, y + 1, uz))
                }) else {
                    continue;
                };
                (y, SHORE)
            };
            if !self.blocks.rock(chunk.get(ux, y, uz)) {
                continue;
            }
            let u = chance(
                self.seed ^ salt,
                x + chunk.pos.x * 16,
                y,
                z + chunk.pos.z * 16,
            );
            // Sand and gravel only on solid ground: nothing may fall.
            let held = !self.blocks.open(chunk.get(ux, y - 1, uz));
            let block = match u {
                u if u < 0.4 && held => self.blocks.gravel,
                u if u < 0.7 && held => self.blocks.sand,
                u if u < 0.85 => self.blocks.clay,
                _ => continue,
            };
            chunk.set(ux, y, uz, block);
        }
    }

    /// Small falls where a pool of the chunk meets a higher one beside it.
    fn steps(&self, chunk: &mut ChunkData<'_>, pools: &Pools) {
        for (x, z) in own() {
            let Some((_, low)) = pools.at(x, z) else {
                continue;
            };
            let Some(high) = SIDES
                .iter()
                .filter_map(|&(dx, dz)| pools.at(x + dx, z + dz).map(|(_, l)| l))
                .filter(|&l| l > low)
                .max()
            else {
                continue;
            };
            let (ax, az) = (x + chunk.pos.x * 16, z + chunk.pos.z * 16);
            if chance(self.seed ^ STEP, ax, 0, az) >= STEP_FALLS {
                continue;
            }
            let (ux, uz) = (to_usize(x), to_usize(z));
            chunk.set(ux, high, uz, self.blocks.flowing);
            for y in low + 1..high {
                chunk.set(ux, y, uz, self.blocks.falling);
            }
        }
    }

    /// A fall from the roof into the pool at `(x, z)` of the chunk: a source set into the
    /// first solid block above the water, falling water below it. Not on the chunk's edge,
    /// where the source's sides lie in the next chunk.
    fn fall(&self, chunk: &mut ChunkData<'_>, pools: &Pools, x: i32, z: i32) {
        if !(1..15).contains(&x) || !(1..15).contains(&z) {
            return;
        }
        let Some((_, level)) = pools.at(x, z) else {
            return;
        };
        let (ux, uz) = (to_usize(x), to_usize(z));
        let mut top = level + 1;
        while top <= level + FALL_MAX && self.blocks.open(chunk.get(ux, top, uz)) {
            top += 1;
        }
        let roof = chunk.get(ux, top, uz);
        if top - level < FALL_MIN
            || top > level + FALL_MAX
            || roof.is_none()
            || roof == Some(self.blocks.water)
            || !self.solid_roof(roof)
        {
            return;
        }
        chunk.set(ux, top, uz, self.blocks.water);
        for (dx, dz) in SIDES {
            let (nx, nz) = (to_usize(x + dx), to_usize(z + dz));
            if self.blocks.open(chunk.get(nx, top, nz)) {
                let rock = self.rock_near(chunk, x + dx, top, z + dz);
                chunk.set(nx, top, nz, rock);
            }
        }
        for y in level + 1..top {
            chunk.set(ux, y, uz, self.blocks.falling);
        }
    }

    /// Whether `roof` is a block a source may be set into: anything but air and fluids.
    fn solid_roof(&self, roof: Option<BlockId>) -> bool {
        !self.blocks.open(roof)
            && roof != Some(self.blocks.flowing)
            && roof != Some(self.blocks.falling)
    }
}

/// The chunk's own columns.
fn own() -> impl Iterator<Item = (i32, i32)> {
    (0..16).flat_map(|z| (0..16).map(move |x| (x, z)))
}

/// A value in `[0, 1)` for the block position under `seed`.
fn chance(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(mix64(
        seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
    ))
}

/// A column index of the chunk (0..16) as an array index.
fn to_usize(v: i32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

/// A grid index as a coordinate.
fn as_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(0)
}

/// The whole block of `v`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates lie far inside i32"
)]
fn whole(v: f64) -> i32 {
    v as i32
}

/// The surface hook filling and sealing the pools of `plan`'s caverns on `model`; `None` when
/// the world has no caverns.
pub(crate) fn build(
    plan: Arc<CavePlan>,
    seed: u64,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    if !plan.any() {
        return Ok(None);
    }
    Ok(Some(Box::new(CaveWater {
        plan,
        model,
        water: Water {
            blocks: Blocks::new(resolver)?,
            seed,
        },
    })))
}
