//! The noise hook: the water of rivers and lakes down to the sea's level, block by block, after
//! the built-in terrain. The sea and the water below its surface are the built-in aquifers';
//! inland they may leave a river at the sea's level dry, so the hook fills its channel too, and
//! the water above a fall into it flows over the edge instead of standing at a wall.
//!
//! Rivers follow their courses exactly ([`soulgen_core::course`]): the hook cuts each channel
//! to its bed, which the terrain's 4-block lattice can only hint at for narrow streams, and
//! fills it to the river's level. Lakes and the edges of channels fill where the terrain lies
//! below the water's level. Where the water lies open beside, below its surface (a level
//! steps down at rapids and waterfalls, a river meets a lake or the sea), it turns to rock: a
//! lip the surface water flows over when the chunk becomes full, marked for post-processing.
//! Where dry land near the water lies below its surface, the land rises to a bank: level with
//! the surface right beside the water, which it holds, then sloping down a block or two with
//! each block away, raggedly, to the land. The water flows over an edge only where its level
//! steps down. No water stands as a wall in the air, none spills over dry land.
//!
//! The built-in carvers cut their caves after the noise step and know only the aquifers'
//! water: they would cut the stone under and beside a shallow river or lake to air, and its
//! bank.
//! [`WaterSeal`] closes such water again right after them, as Vanilla's carvers stay clear of
//! water: the cave's ceiling stays below the bed.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::course::{Channel, Course};
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::role::{Bounds, Reach, WaterBodies};
use soulgen_core::scratch::ColumnOwner;
use soulgen_noise::gradient2;
use soulgen_noise::hash::at2;

use super::{HEIGHT, LATTICE, LATTICE_SHIFT, RIVER, WATER_LEVEL, lattice_point};
use crate::model::Model;

/// How far beyond a channel's edge its level holds, blocks: the terrain's lattice spreads a
/// channel's dip up to a lattice cell's diagonal wider.
const EDGE_BLOCKS: f64 = 6.0;
/// How far before a waterfall the water beside its channel ends, blocks: only the channel's
/// own water falls over the edge, a fall as narrow as the river.
const FALL_MARGIN_BLOCKS: f64 = 4.0;
/// Air the hook clears above a river's water in its channel, blocks.
const HEADROOM_BLOCKS: i32 = 2;
/// How far below a waterfall the hook clears the air up to the water above it, blocks along
/// the river, on average: past the slope the terrain's lattice makes of the fall (a lattice
/// cell's diagonal), so the water falls freely into its pool.
const NOTCH_BLOCKS: f64 = 6.0;
/// Salt of the noise that frays the sides and the end of the notch a waterfall falls through.
const NOTCH_SALT: u64 = 0x6e6f_7463_6821;
/// The most air below a water level the hook fills in one column; deeper, it closes the water
/// with stone (a cave under a river).
const MAX_FILL_BLOCKS: i32 = 48;
/// Columns around the chunk the hook computes water for: as far as a bank slopes down from
/// the water. A whole lattice cell, so the lake cells the hook needs stay the chunk's and one
/// around ([`WaterHook::lake_levels`]).
pub(super) const BANK_BLOCKS: usize = LATTICE as usize;
/// Columns per side of the area the hook computes water for: the chunk and the ring around it.
pub(super) const RING: usize = 16 + 2 * BANK_BLOCKS;
/// No bank in a column ([`WaterHook::banks`]), far below any so steps never overflow.
const NO_BANK: i32 = i32::MIN / 2;
/// Salt of the hash choosing how steeply a bank drops at each column.
const BANK_SALT: u64 = 0x6261_6e6b_7321;
/// The four sideways neighbours of a column, `(dx, dz)`.
const SIDES: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
/// How deep the seal closes a chunk's border beside lake water of the next chunk, blocks:
/// lakes are shallow at their shores.
const SHORE_BLOCKS: i32 = 6;
/// Lattice points per side of the chunk and its ring: one before the chunk, the chunk's and
/// the one after its far edge.
const SIDE: usize = 16 / LATTICE as usize + 3;
/// No water in a column.
pub(super) const DRY: i32 = i32::MIN;

thread_local! {
    /// The water bodies and courses near the chunk in hand, reused across calls.
    static NEAR: RefCell<(WaterBodies, Vec<(Reach, Course)>)> =
        const { RefCell::new((WaterBodies { reaches: Vec::new(), lakes: Vec::new() }, Vec::new())) };
}

/// Fills rivers and lakes with water.
#[derive(Debug, Clone)]
pub(crate) struct WaterHook {
    model: Arc<Model>,
    owner: ColumnOwner,
    sea_level: i32,
    water: BlockId,
    air: BlockId,
    stone: BlockId,
}

/// Closes the water of rivers and lakes from the caves the built-in carvers cut below it.
#[derive(Debug)]
pub(crate) struct WaterSeal {
    /// Where the water of the next chunks stands.
    hook: WaterHook,
    sea_level: i32,
    water: BlockId,
    air: BlockId,
    stone: BlockId,
}

/// The water of one column.
#[derive(Debug, Clone, Copy)]
struct Column {
    /// Y of the highest water block, [`DRY`] for none.
    top: i32,
    /// Y of the lowest water block if the column lies in a channel.
    bed: Option<i32>,
    /// Y of the highest block cleared to air above the water.
    clear: i32,
}

const NONE: Column = Column {
    top: DRY,
    bed: None,
    clear: DRY,
};

impl WaterHook {
    /// The hook of `model`, sharing the per-thread columns of `owner` with its densities.
    pub(crate) fn new(
        model: &Arc<Model>,
        owner: ColumnOwner,
        resolver: &dyn Resolver,
    ) -> soulgen_core::Result<Self> {
        Ok(Self {
            model: Arc::clone(model),
            owner,
            sea_level: model.sea_level(),
            water: resolver.block("minecraft:water")?,
            air: resolver.block("minecraft:air")?,
            stone: resolver.block("minecraft:stone")?,
        })
    }

    /// The water of the columns of the chunk and the ring around it; of the ring's only if
    /// `ring_only`.
    fn water(&self, chunk: &ChunkData<'_>, ring_only: bool) -> [Column; RING * RING] {
        NEAR.with_borrow_mut(|(bodies, courses)| {
            let (x0, z0) = (f64::from(chunk.pos.x * 16), f64::from(chunk.pos.z * 16));
            let pad = 1.0 + EDGE_BLOCKS;
            bodies.clear();
            self.model.water_bodies(
                Bounds {
                    x0: x0 - pad,
                    z0: z0 - pad,
                    x1: x0 + 16.0 + pad,
                    z1: z0 + 16.0 + pad,
                },
                bodies,
            );
            courses.clear();
            courses.extend(
                bodies
                    .reaches
                    .iter()
                    .filter(|r| r.level[0] >= crate::as_f32(self.sea_level))
                    .map(|r| (*r, r.course())),
            );
            // Lake water stands well inside its lake's bounds: without a lake near, none.
            let lakes = if bodies.lakes.is_empty() {
                [[f32::NEG_INFINITY; 6]; 6]
            } else {
                self.lake_levels(chunk)
            };
            self.columns(chunk, courses, &lakes, ring_only)
        })
    }

    /// The highest water block of a river or lake in each column of the chunk and the ring
    /// around it ([`RING`] columns per side, from [`BANK_BLOCKS`] before the chunk's corner);
    /// [`DRY`] where the hook places none.
    pub(super) fn tops(&self, chunk: &ChunkData<'_>) -> [i32; RING * RING] {
        self.water(chunk, false).map(|c| c.top)
    }

    /// The water of the columns of the chunk and the ring around it with the `lakes`' levels
    /// ([`Self::lake_levels`]), see [`Self::water`].
    fn columns(
        &self,
        chunk: &ChunkData<'_>,
        courses: &[(Reach, Course)],
        lakes: &[[f32; 6]; 6],
        ring_only: bool,
    ) -> [Column; RING * RING] {
        let mut out = [NONE; RING * RING];
        let ring = to_i32(BANK_BLOCKS);
        let (x0, z0) = (chunk.pos.x * 16 - ring, chunk.pos.z * 16 - ring);
        // The columns right beside the chunk, without its corners.
        let beside = |i: usize, j: usize| {
            let edge = |v: usize| v + 1 == BANK_BLOCKS || v == BANK_BLOCKS + 16;
            let along = |v: usize| (BANK_BLOCKS..BANK_BLOCKS + 16).contains(&v);
            (edge(i) && along(j)) || (edge(j) && along(i))
        };
        for (k, o) in out.iter_mut().enumerate() {
            let (i, j) = (k % RING, k / RING);
            if ring_only && !beside(i, j) {
                continue;
            }
            let (x, z) = (x0 + to_i32(i), z0 + to_i32(j));
            *o = river(courses, x, z).unwrap_or_else(|| {
                let level = lakes[cell(i)][cell(j)];
                Column {
                    top: water_top(level),
                    bed: None,
                    clear: DRY,
                }
            });
            if o.top < self.sea_level - 1 {
                *o = NONE;
            }
        }
        out
    }

    /// The level of lake water in each lattice cell of the chunk and its ring: the highest of
    /// its corners where water stands above the ground outside a channel (whose water
    /// [`river`] places), also on a river's banks and floodplain, so a lake reaches right up to
    /// the rivers flowing into and out of it. The ring's cells are those the next chunks see
    /// too, so both sides of a chunk border agree where water stands.
    fn lake_levels(&self, chunk: &ChunkData<'_>) -> [[f32; 6]; 6] {
        let mut corners = [f32::NEG_INFINITY; SIDE * SIDE];
        let ring = to_i32(BANK_BLOCKS);
        let (i0, j0) = (
            (chunk.pos.x * 16 - ring) >> LATTICE_SHIFT,
            (chunk.pos.z * 16 - ring) >> LATTICE_SHIFT,
        );
        for (k, c) in corners.iter_mut().enumerate() {
            let at = [i0 + to_i32(k % SIDE), j0 + to_i32(k / SIDE)];
            let v = lattice_point(&self.model, self.owner, at);
            if v[WATER_LEVEL] > v[HEIGHT] + 0.25 && v[RIVER] < 1.0 {
                *c = v[WATER_LEVEL];
            }
        }
        let at = |i: usize, j: usize| corners.get(j * SIDE + i).copied();
        let mut cells = [[f32::NEG_INFINITY; 6]; 6];
        for (i, row) in cells.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)]
                    .into_iter()
                    .flatten()
                    .fold(f32::NEG_INFINITY, f32::max);
            }
        }
        cells
    }

    /// Writes the water of `column` at `(x, z)` of the chunk; whether it placed any.
    fn place(&self, chunk: &mut ChunkData<'_>, x: usize, z: usize, column: Column) -> bool {
        let is_air = |chunk: &ChunkData<'_>, y: i32| chunk.get(x, y, z) == Some(self.air);
        let top = column.top;
        let mut y = match column.bed {
            Some(bed) if bed <= top => {
                for y in top + 1..=column.clear {
                    if chunk
                        .get(x, y, z)
                        .is_some_and(|b| b != self.air && b != self.water)
                    {
                        chunk.set(x, y, z, self.air);
                    }
                }
                for y in bed..=top {
                    chunk.set(x, y, z, self.water);
                }
                bed - 1
            }
            _ if is_air(chunk, top) => top,
            _ => return false,
        };
        let lowest = y - MAX_FILL_BLOCKS;
        while y > lowest && is_air(chunk, y) {
            chunk.set(x, y, z, self.water);
            y -= 1;
        }
        if is_air(chunk, y) {
            chunk.set(x, y, z, self.stone);
        }
        true
    }

    /// Raises the dry columns of the chunk near water to a bank: level with the water's surface
    /// right beside it, which holds the water, then a block lower with each block away, or two
    /// at some columns, so the bank slopes raggedly down to the land instead of standing as a
    /// wall. `placed` tells which columns of the chunk got water; columns of the ring hold the
    /// water [`Self::columns`] gives them, as their own chunk sees it. A bank does not reach
    /// across water: lower water beside keeps its own.
    fn banks(
        &self,
        chunk: &mut ChunkData<'_>,
        columns: &[Column; RING * RING],
        placed: &[bool; 256],
    ) {
        let inside = |i: usize, j: usize| {
            (BANK_BLOCKS..BANK_BLOCKS + 16).contains(&i)
                && (BANK_BLOCKS..BANK_BLOCKS + 16).contains(&j)
        };
        let mut wet = [false; RING * RING];
        let mut bank = [NO_BANK; RING * RING];
        for (k, column) in columns.iter().enumerate() {
            let (i, j) = (k % RING, k / RING);
            let stands = if inside(i, j) {
                placed[(j - BANK_BLOCKS) * 16 + i - BANK_BLOCKS]
            } else {
                column.top != DRY
            };
            if stands {
                wet[k] = true;
                // One step down from here is the surface itself.
                bank[k] = column.top + 1;
            }
        }
        if !wet.contains(&true) {
            return;
        }
        let ring = to_i32(BANK_BLOCKS);
        let (x0, z0) = (chunk.pos.x * 16 - ring, chunk.pos.z * 16 - ring);
        let at = |i: i32, j: i32| {
            (usize::try_from(i).ok().filter(|&i| i < RING))
                .zip(usize::try_from(j).ok().filter(|&j| j < RING))
                .map(|(i, j)| j * RING + i)
        };
        // How far each dry column drops below the best bank beside it: one block right beside
        // the water, which it holds, else one or two.
        let mut step = [1; RING * RING];
        for (k, s) in step.iter_mut().enumerate() {
            let (i, j) = (to_i32(k % RING), to_i32(k / RING));
            let beside = SIDES
                .iter()
                .any(|&(dx, dz)| at(i + dx, j + dz).is_some_and(|n| wet[n]));
            if !wet[k] && !beside {
                *s += i32::from(at2(BANK_SALT, x0 + i, z0 + j) & 1 == 1);
            }
        }
        // Each round reaches a block farther: after the ring's width, every column of the chunk
        // has its bank from all water that close, the same as the next chunks see it.
        for _ in 0..BANK_BLOCKS {
            let last = bank;
            for (k, b) in bank.iter_mut().enumerate() {
                if wet[k] {
                    continue;
                }
                let (i, j) = (to_i32(k % RING), to_i32(k / RING));
                let mut best = NO_BANK;
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if let Some(n) = at(i + dx, j + dz) {
                            best = best.max(last[n]);
                        }
                    }
                }
                *b = (*b).max(best - step[k]);
            }
        }
        for z in 0..16 {
            for x in 0..16 {
                let surface = bank[(z + BANK_BLOCKS) * RING + x + BANK_BLOCKS];
                if placed[z * 16 + x] || surface <= NO_BANK / 2 {
                    continue;
                }
                let lowest = surface - MAX_FILL_BLOCKS;
                let mut y = surface;
                while y > lowest && chunk.get(x, y, z) == Some(self.air) {
                    chunk.set(x, y, z, self.stone);
                    y -= 1;
                }
            }
        }
    }

    /// Holds the water placed at `(x, z)` of the chunk where it lies open beside:
    /// below its surface it turns to rock, a lip; its surface is marked to flow over the edge.
    fn hold(
        &self,
        chunk: &mut ChunkData<'_>,
        (x, z): (usize, usize),
        columns: &[Column; RING * RING],
    ) {
        let k = (z + BANK_BLOCKS) * RING + x + BANK_BLOCKS;
        let open = |chunk: &ChunkData<'_>, y: i32| {
            SIDES.iter().any(|&(dx, dz)| {
                let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
                match (usize::try_from(nx), usize::try_from(nz)) {
                    (Ok(nx), Ok(nz)) if nx < 16 && nz < 16 => {
                        chunk.get(nx, y, nz) == Some(self.air)
                    }
                    _ => {
                        let n = usize::try_from(to_i32(k) + dz * to_i32(RING) + dx).unwrap_or(0);
                        self.ring_open(columns[n], y)
                    }
                }
            })
        };
        let top = columns[k].top;
        if open(chunk, top) {
            chunk.mark(x, top, z);
        }
        let mut y = top - 1;
        while chunk.get(x, y, z) == Some(self.water) {
            if open(chunk, y) {
                chunk.set(x, y, z, self.stone);
            }
            y -= 1;
        }
    }

    /// Whether the block at `y` of a ring column with `column`'s water may be air: above
    /// lower water. A dry ring column rises to the water beside it in its own chunk.
    fn ring_open(&self, column: Column, y: i32) -> bool {
        y >= self.sea_level && column.top != DRY && y > column.top
    }
}

impl WaterSeal {
    /// The seal of `hook`'s water.
    pub(crate) fn new(hook: &WaterHook) -> Self {
        Self {
            hook: hook.clone(),
            sea_level: hook.sea_level,
            water: hook.water,
            air: hook.air,
            stone: hook.stone,
        }
    }

    /// Closes the chunk's border beside the water of the next chunks, which the seal cannot
    /// see: air the carvers cut there turns to stone down to the water's bed, except above
    /// the chunk's own lower water, where the next chunk's water flows down.
    fn seal_border(&self, chunk: &mut ChunkData<'_>) {
        let columns = self.hook.water(chunk, true);
        for k in 0..256 {
            let (x, z) = (k % 16, k / 16);
            if !(x == 0 || x == 15 || z == 0 || z == 15) {
                continue;
            }
            for (dx, dz) in SIDES {
                let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
                if (0..16).contains(&nx) && (0..16).contains(&nz) {
                    continue;
                }
                let ring = to_i32(BANK_BLOCKS);
                let n = usize::try_from((nz + ring) * to_i32(RING) + nx + ring).unwrap_or(0);
                let c = columns[n];
                if c.top == DRY
                    || (chunk.get(x, c.top, z) == Some(self.air)
                        && self.over_water(chunk, x, c.top, z))
                {
                    continue;
                }
                let bed = c.bed.unwrap_or(c.top - SHORE_BLOCKS + 1);
                for y in bed..=c.top {
                    if chunk.get(x, y, z) == Some(self.air) {
                        chunk.set(x, y, z, self.stone);
                    }
                }
            }
        }
    }

    /// Turns the air beside the water at `(x, y, z)` of the chunk to stone; at the water's
    /// `surface` only where no lower water lies below it: there the water flows down.
    fn seal_sides(&self, chunk: &mut ChunkData<'_>, x: usize, y: i32, z: usize, surface: bool) {
        for (dx, dz) in SIDES {
            let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
            if let (Ok(nx), Ok(nz)) = (usize::try_from(nx), usize::try_from(nz))
                && chunk.get(nx, y, nz) == Some(self.air)
                && !(surface && self.over_water(chunk, nx, y, nz))
            {
                chunk.set(nx, y, nz, self.stone);
            }
        }
    }

    /// Whether the first block below the air at `(x, y, z)` of the chunk is water.
    fn over_water(&self, chunk: &ChunkData<'_>, x: usize, mut y: i32, z: usize) -> bool {
        while chunk.get(x, y, z) == Some(self.air) {
            y -= 1;
        }
        chunk.get(x, y, z) == Some(self.water)
    }
}

impl Hook for WaterSeal {
    fn step(&self) -> Step {
        Step::Surface
    }

    /// Walks each column down from the sky to its first solid block, layer by layer: air right
    /// below water above the sea turns to stone, and so does air beside it below its surface,
    /// and beside its surface where no lower water lies below (a bank the carvers cut); then
    /// the chunk's border beside the next chunks' water.
    fn run(&self, chunk: &mut ChunkData<'_>) {
        // Per column: Y of its water's surface, `DRY` while none was met, `DONE` once solid.
        const DONE: i32 = i32::MAX;
        if chunk.width() != 16 {
            return;
        }
        let mut surface = [DRY; 256];
        let mut left = surface.len();
        let mut started = false;
        let height = i32::try_from(chunk.height).unwrap_or(0);
        for y in (chunk.min_y..chunk.min_y + height).rev() {
            if !started {
                // The sky's layers, skipped whole (`fold` without an early exit vectorizes).
                let base = usize::try_from(y - chunk.min_y).unwrap_or(0) * 256;
                let empty = chunk
                    .blocks
                    .get(base..base + 256)
                    .is_some_and(|layer| layer.iter().fold(0, |a, &b| a | (b ^ self.air.0)) == 0);
                if empty {
                    continue;
                }
                started = true;
            }
            for (k, s) in surface.iter_mut().enumerate() {
                if *s == DONE {
                    continue;
                }
                let (x, z) = (k % 16, k / 16);
                let block = chunk.get(x, y, z);
                let done = if block == Some(self.water) {
                    if *s == DRY {
                        *s = y;
                    }
                    if y < *s || y >= self.sea_level {
                        self.seal_sides(chunk, x, y, z, y == *s);
                    }
                    // The sea's water is the aquifers'.
                    *s < self.sea_level
                } else if block == Some(self.air) {
                    if *s != DRY {
                        chunk.set(x, y, z, self.stone);
                    }
                    *s != DRY
                } else {
                    true
                };
                if done {
                    *s = DONE;
                    left -= 1;
                }
            }
            if left == 0 {
                break;
            }
        }
        self.seal_border(chunk);
    }
}

impl Hook for WaterHook {
    fn step(&self) -> Step {
        Step::Noise
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.radius != 0 {
            return;
        }
        let columns = self.water(chunk, false);
        let mut placed = [false; 256];
        for z in 0..16 {
            for x in 0..16 {
                let column = columns[(z + BANK_BLOCKS) * RING + x + BANK_BLOCKS];
                placed[z * 16 + x] = column.top != DRY && self.place(chunk, x, z, column);
            }
        }
        // Only once all water stands is it known where it lies open.
        self.banks(chunk, &columns, &placed);
        for z in 0..16 {
            for x in 0..16 {
                if placed[z * 16 + x] {
                    self.hold(chunk, (x, z), &columns);
                }
            }
        }
    }
}

/// The river water of column `(x, z)`: of the channel it lies most inside of.
fn river(courses: &[(Reach, Course)], x: i32, z: i32) -> Option<Column> {
    let (cx, cz) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
    let mut best: Option<(f64, Column)> = None;
    for (reach, course) in courses {
        let Some(c) = reach.channel(course, cx, cz, EDGE_BLOCKS) else {
            continue;
        };
        if c.bed.is_none() && !c.pool && before_fall(reach, c.t) {
            continue;
        }
        let inside = c.distance / c.half_width.max(0.5);
        if best.is_some_and(|(b, _)| b <= inside) {
            continue;
        }
        let top = water_top(c.level);
        let bed = c.bed.map(|b| to_i32_f(b.ceil()));
        let channel = Column {
            top,
            bed,
            clear: top + HEADROOM_BLOCKS,
        };
        let column = if !c.pool {
            channel
        } else if under_fall(reach, &c, cx, cz) {
            Column {
                clear: water_top(c.upper) + 1,
                ..channel
            }
        } else if c.distance < c.half_width {
            channel
        } else {
            // Around where the water falls, the pool fills the terrain below its level as a
            // lake does: the rock of the walls around it stays, and the faces break it up.
            Column {
                bed: None,
                clear: DRY,
                ..channel
            }
        };
        best = Some((inside, column));
    }
    best.map(|(_, c)| c)
}

/// Whether `(x, z)` with channel `c` of `reach`, in a plunge pool, lies where the water falls
/// into it: a ragged strip along the middle of the channel, [`NOTCH_BLOCKS`] below the fall,
/// about. There the air is cleared up to the water above the fall, a notch the water falls
/// through; the rest of the channel's edge holds its water, so the fall is narrower than the
/// river, and the walls beside and behind it are the terrain's.
fn under_fall(reach: &Reach, c: &Channel, x: f64, z: f64) -> bool {
    let (dx, dz) = (reach.to[0] - reach.from[0], reach.to[1] - reach.from[1]);
    let length = (dx * dx + dz * dz).sqrt().max(1.0);
    let Some(fall) = (0..reach.steps.max(1))
        .map_while(|k| reach.fall_at(k))
        .filter(|&at| at <= c.t)
        .reduce(f64::max)
    else {
        return false;
    };
    let seed = reach.seed() ^ NOTCH_SALT;
    let side = (0.7 * c.half_width + 0.8 * gradient2(seed, x / 5.0, z / 5.0)).max(1.0);
    let along = NOTCH_BLOCKS + 2.0 * gradient2(seed.rotate_left(17), x / 7.0, z / 7.0);
    c.distance < side && (c.t - fall) * length < along
}

/// Whether `t` along `reach` lies right before one of its waterfalls ([`FALL_MARGIN_BLOCKS`]).
fn before_fall(reach: &Reach, t: f64) -> bool {
    let (dx, dz) = (reach.to[0] - reach.from[0], reach.to[1] - reach.from[1]);
    let length = (dx * dx + dz * dz).sqrt().max(1.0);
    (0..reach.steps.max(1))
        .map_while(|k| reach.fall_at(k))
        .any(|at| (-1.0..FALL_MARGIN_BLOCKS).contains(&((at - t) * length)))
}

/// Y of the highest water block below a water surface at `level`.
fn water_top(level: f32) -> i32 {
    to_i32_f(f64::from(level).floor()) - 1
}

/// The lattice cell (of [`WaterHook::lake_levels`]) of ring column `i`.
fn cell(i: usize) -> usize {
    // The ring's first column lies this far into its lattice cell.
    let into = (16 * LATTICE as usize - BANK_BLOCKS) % LATTICE as usize;
    (i + into) >> LATTICE_SHIFT
}

fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "water levels and beds are block heights, clamped to i32 first"
)]
fn to_i32_f(v: f64) -> i32 {
    v.clamp(-1e9, 1e9) as i32
}

#[cfg(test)]
mod tests {
    use soulgen_config::Config;
    use soulgen_core::block::BiomeId;
    use soulgen_core::headless::OwnedChunk;
    use soulgen_core::pos::ChunkPos;
    use soulgen_core::seed::WorldSeed;

    use super::*;

    const AIR: u32 = 0;
    const STONE: u32 = 1;
    const WATER: u32 = 2;

    struct Ids;

    impl Resolver for Ids {
        fn block(&self, state: &str) -> soulgen_core::Result<BlockId> {
            Ok(BlockId(match state {
                "minecraft:air" => AIR,
                "minecraft:stone" => STONE,
                _ => WATER,
            }))
        }

        fn biome(&self, _: &str) -> soulgen_core::Result<BiomeId> {
            Ok(BiomeId(0))
        }
    }

    /// A chunk of `hook`'s model as the built-in terrain makes it: stone below the height, the
    /// sea's water up to its level, air above.
    fn terrain(hook: &WaterHook, pos: ChunkPos) -> OwnedChunk {
        let mut chunk = OwnedChunk::new(pos, -64, 384, AIR, 0);
        let mut data = chunk.data();
        for z in 0..16 {
            for x in 0..16 {
                let (bx, bz) = (pos.x * 16 + to_i32(x), pos.z * 16 + to_i32(z));
                let height = to_i32_f(f64::from(hook.model.column(bx, bz).height).ceil());
                for y in -64..height.max(hook.sea_level) {
                    let block = if y < height { STONE } else { WATER };
                    data.set(x, y, z, BlockId(block));
                }
            }
        }
        chunk
    }

    /// The water bodies of an area of `model` far inland.
    fn inland(model: &Model) -> WaterBodies {
        inland_areas(model).next().unwrap()
    }

    /// The water bodies of areas 6000 blocks wide around inland points along the x axis, from
    /// west to east.
    fn inland_areas(model: &Model) -> impl Iterator<Item = WaterBodies> + '_ {
        (0..200)
            .map(|i| f64::from(i * 512 - 50_000))
            .filter(|&x| {
                soulgen_core::role::Land::column(model, x, 0.0)
                    .0
                    .continent
                    .coast_distance
                    > 1500.0
            })
            .map(|x| {
                let mut bodies = WaterBodies::default();
                model.water_bodies(
                    Bounds {
                        x0: x - 3000.0,
                        z0: -3000.0,
                        x1: x + 3000.0,
                        z1: 3000.0,
                    },
                    &mut bodies,
                );
                bodies
            })
    }

    /// The middle of a river's channel above the sea fills with water up to its level, the
    /// same way every time.
    #[test]
    fn rivers_fill_their_channels_to_their_level() {
        let model = Arc::new(Model::new(&Config::default(), WorldSeed::new(7)).unwrap());
        let hook = WaterHook::new(&model, ColumnOwner::unique(), &Ids).unwrap();
        let bodies = inland(&model);
        let reach = bodies
            .reaches
            .iter()
            .find(|r| r.order >= 2 && r.fall.is_none() && r.level[1] > 70.0 && r.width[0] > 4.0)
            .unwrap();
        let [px, pz] = reach.point(0.5).map(|v| to_i32_f(v.floor()));
        let pos = ChunkPos {
            x: px >> 4,
            z: pz >> 4,
        };
        let mut chunk = terrain(&hook, pos);
        hook.run(&mut chunk.data());
        let (lx, lz) = (
            usize::try_from(px & 15).unwrap(),
            usize::try_from(pz & 15).unwrap(),
        );
        let top = water_top(reach.level_at(0.5));
        let data = chunk.data();
        assert_eq!(data.get(lx, top, lz), Some(BlockId(WATER)));
        assert_eq!(data.get(lx, top + 1, lz), Some(BlockId(AIR)));
        let mut again = terrain(&hook, pos);
        hook.run(&mut again.data());
        assert_eq!(chunk.blocks, again.blocks);
    }

    /// Where the water's level steps down (a waterfall into its pool, a river into a lake or
    /// the sea, rivers joining), no water stands open beside below its surface, nor above air;
    /// surface water open beside is marked to flow over the edge. Chunk borders included.
    #[test]
    fn water_never_stands_open_beside() {
        let model = Arc::new(Model::new(&Config::default(), WorldSeed::new(7)).unwrap());
        let hook = WaterHook::new(&model, ColumnOwner::unique(), &Ids).unwrap();
        let spots_of = |bodies: &WaterBodies| {
            let reaches = &bodies.reaches;
            let fall = reaches
                .iter()
                .find_map(|r| r.fall.map(|t| r.point(f64::from(t))));
            let lake = reaches.iter().find(|r| {
                bodies.lakes.iter().any(|l| {
                    let b = l.bounds;
                    (b.x0..=b.x1).contains(&r.to[0]) && (b.z0..=b.z1).contains(&r.to[1])
                })
            });
            let sea = reaches
                .iter()
                .find(|r| r.level[1] <= crate::as_f32(hook.sea_level) + 1.0);
            let joint = reaches.iter().enumerate().find_map(|(i, r)| {
                reaches[i + 1..]
                    .iter()
                    .any(|o| (o.to[0] - r.to[0]).abs() + (o.to[1] - r.to[1]).abs() < 0.5)
                    .then_some(r.to)
            });
            [fall, lake.map(|r| r.to), sea.map(|r| r.to), joint]
        };
        // The first inland area that has all four.
        let spots = inland_areas(&model)
            .take(8)
            .map(|bodies| spots_of(&bodies))
            .find(|spots| spots.iter().all(Option::is_some))
            .expect("an inland area with a fall, a lake, the sea and a joint");
        for [sx, sz] in spots.into_iter().flatten() {
            let (chunks, [x0, z0]) = watered(&hook, sx, sz);
            let block = |x, y, z| block_at(&chunks, [x0, z0], x, y, z);
            let marks: Vec<[i32; 3]> = chunks.iter().flat_map(|c| c.marks.clone()).collect();
            let mut bad = Vec::new();
            for z in z0..z0 + 48 {
                for x in x0..x0 + 48 {
                    for y in hook.sea_level - 1..320 {
                        if block(x, y, z) != Some(WATER) {
                            continue;
                        }
                        let open = SIDES
                            .iter()
                            .any(|&(dx, dz)| block(x + dx, y, z + dz) == Some(AIR));
                        let surface = block(x, y + 1, z) != Some(WATER);
                        let flows = surface && marks.contains(&[x, y, z]);
                        if (open && !flows) || block(x, y - 1, z) == Some(AIR) {
                            bad.push([x, y, z]);
                        }
                    }
                }
            }
            assert!(
                bad.is_empty(),
                "{} open water blocks near {sx},{sz}: {:?}",
                bad.len(),
                &bad[..bad.len().min(8)]
            );
        }
    }

    /// Where the land beside a river or lake lies below its surface (a stream above flat land,
    /// a river by a dip, a lake's shore), a bank holds the water: no surface water flows over
    /// dry land, only down to lower water. Spots of the test server's world (seed `soulgen`).
    #[test]
    fn water_never_spills_over_dry_land() {
        let model =
            Arc::new(Model::new(&Config::default(), WorldSeed::new(-2_022_051_715)).unwrap());
        let hook = WaterHook::new(&model, ColumnOwner::unique(), &Ids).unwrap();
        for (sx, sz) in [(3850.0, -8352.0), (9470.0, 2240.0), (11450.0, -2610.0)] {
            let (chunks, [x0, z0]) = watered(&hook, sx, sz);
            let block = |x, y, z| block_at(&chunks, [x0, z0], x, y, z);
            let mut spills = Vec::new();
            for z in z0..z0 + 48 {
                for x in x0..x0 + 48 {
                    for y in hook.sea_level - 1..320 {
                        if block(x, y, z) != Some(WATER) || block(x, y + 1, z) == Some(WATER) {
                            continue;
                        }
                        let dry = SIDES.iter().any(|&(dx, dz)| {
                            let mut below = y;
                            while block(x + dx, below, z + dz) == Some(AIR) {
                                below -= 1;
                            }
                            below < y && block(x + dx, below, z + dz) == Some(STONE)
                        });
                        if dry {
                            spills.push([x, y, z]);
                        }
                    }
                }
            }
            assert!(
                spills.is_empty(),
                "{} spills near {sx},{sz}: {:?}",
                spills.len(),
                &spills[..spills.len().min(8)]
            );
        }
    }

    /// A lake fills right up to the river flowing into it, also across the river's banks and
    /// floodplain: no strip of land cuts the river off from the lake. The mouth of a river into
    /// a lake in the test server's world (seed `soulgen`).
    #[test]
    fn lakes_fill_up_to_their_rivers() {
        let model =
            Arc::new(Model::new(&Config::default(), WorldSeed::new(-2_022_051_715)).unwrap());
        let hook = WaterHook::new(&model, ColumnOwner::unique(), &Ids).unwrap();
        let (chunks, [x0, z0]) = watered(&hook, 19_900.0, -1_768.0);
        let mut dry = Vec::new();
        for z in z0..z0 + 48 {
            for x in x0..x0 + 48 {
                // Columns the lake covers two blocks deep or more, beside the channel.
                let c = model.column(x, z);
                let top = water_top(c.water_level);
                if c.river < 1.0
                    && to_i32_f(f64::from(c.height).ceil()) < top
                    && block_at(&chunks, [x0, z0], x, top, z) != Some(WATER)
                {
                    dry.push([x, top, z]);
                }
            }
        }
        assert!(
            dry.is_empty(),
            "{} dry lake columns: {:?}",
            dry.len(),
            &dry[..dry.len().min(8)]
        );
    }

    /// The 3×3 chunks around `(sx, sz)` with their water, and the first block of the first.
    fn watered(hook: &WaterHook, sx: f64, sz: f64) -> (Vec<OwnedChunk>, [i32; 2]) {
        let (cx, cz) = (to_i32_f(sx.floor()) >> 4, to_i32_f(sz.floor()) >> 4);
        let mut chunks = Vec::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let mut chunk = terrain(
                    hook,
                    ChunkPos {
                        x: cx + dx,
                        z: cz + dz,
                    },
                );
                hook.run(&mut chunk.data());
                chunks.push(chunk);
            }
        }
        (chunks, [(cx - 1) * 16, (cz - 1) * 16])
    }

    /// The block at `(x, y, z)` of the 3×3 `chunks` from `[x0, z0]`, `None` outside.
    fn block_at(chunks: &[OwnedChunk], [x0, z0]: [i32; 2], x: i32, y: i32, z: i32) -> Option<u32> {
        let (i, j) = (x - x0, z - z0);
        if !(0..48).contains(&i) || !(0..48).contains(&j) {
            return None;
        }
        let chunk = &chunks[usize::try_from(j / 16 * 3 + i / 16).ok()?];
        let at = usize::try_from(((y + 64) * 16 + j % 16) * 16 + i % 16).ok()?;
        chunk.blocks.get(at).copied()
    }

    /// Where the built-in carvers cut a cave right under and beside a river's shallow bed
    /// (only rock, never water, as they do), the seal closes the water again: no water above
    /// air, none open beside below its surface.
    #[test]
    fn caves_stay_closed_under_water() {
        let model = Arc::new(Model::new(&Config::default(), WorldSeed::new(7)).unwrap());
        let hook = WaterHook::new(&model, ColumnOwner::unique(), &Ids).unwrap();
        let seal = WaterSeal::new(&hook);
        let bodies = inland(&model);
        let reach = bodies
            .reaches
            .iter()
            .find(|r| r.order >= 2 && r.fall.is_none() && r.level[1] > 70.0 && r.width[0] > 4.0)
            .unwrap();
        let [px, pz] = reach.point(0.5).map(|v| to_i32_f(v.floor()));
        let top = water_top(reach.level_at(0.5));
        let pos = ChunkPos {
            x: px >> 4,
            z: pz >> 4,
        };
        let mut chunk = terrain(&hook, pos);
        let mut data = chunk.data();
        hook.run(&mut data);
        // A cave of radius 10 around the river's middle from 6 blocks below its water's top.
        let mut carved = 0;
        for z in 0..16 {
            for x in 0..16 {
                let (dx, dz) = (pos.x * 16 + to_i32(x) - px, pos.z * 16 + to_i32(z) - pz);
                if dx * dx + dz * dz > 100 {
                    continue;
                }
                for y in top - 6..=top {
                    if data.get(x, y, z) == Some(BlockId(STONE)) {
                        data.set(x, y, z, BlockId(AIR));
                        carved += 1;
                    }
                }
            }
        }
        assert!(carved > 0);
        seal.run(&mut data);
        let mut bad = Vec::new();
        for z in 0..16 {
            for x in 0..16 {
                let surface = (hook.sea_level..320)
                    .rev()
                    .find(|&y| data.get(x, y, z) == Some(BlockId(WATER)));
                for y in hook.sea_level..=surface.unwrap_or(hook.sea_level) {
                    if data.get(x, y, z) != Some(BlockId(WATER)) {
                        continue;
                    }
                    let open = surface.is_some_and(|s| y < s)
                        && SIDES.iter().any(|&(dx, dz)| {
                            let (nx, nz) = (to_i32(x) + dx, to_i32(z) + dz);
                            match (usize::try_from(nx), usize::try_from(nz)) {
                                (Ok(nx), Ok(nz)) if nx < 16 && nz < 16 => {
                                    data.get(nx, y, nz) == Some(BlockId(AIR))
                                }
                                _ => false,
                            }
                        });
                    if open || data.get(x, y - 1, z) == Some(BlockId(AIR)) {
                        bad.push([to_i32(x), y, to_i32(z)]);
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} open water blocks: {bad:?}", bad.len());
    }
}
