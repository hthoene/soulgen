//! Waterfalls of the wonders: those of floating islands (T1) and the caves behind the tall
//! waterfalls of rivers (F13, [`FallCaves`]).
//!
//! The waterfalls of floating islands: a spring on the rim of an island whose water falls
//! free to a plunge pool dug into the ground below. The noise hook places both right after the
//! built-in terrain, from the island's blocks in the chunk, so the fall starts exactly at the
//! rim the host's interpolation made.
//!
//! The spring is one source block on the rim's top, with the drop right beside it: Vanilla's
//! water flows only towards the nearest drop, so it runs over the edge and falls as one column.
//! The pool (3 × 3, two deep) lies below the lowest ground around it, so its water stays in.
//! Where the rim or the pool would leave the chunk's inner columns, or anything but air lies
//! below the rim, the island keeps dry: no water ever stands open.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::role::{Bounds, Reach, WaterBodies};
use soulgen_core::sculpt::Placed;

use super::islands::{direction, fall_distance};
use super::shapes::Lens;
use crate::model::Model;

/// Columns from the chunk's edge the rim and the pool's centre must keep: the pool and the
/// ground around it lie in the chunk.
const MARGIN: i32 = 2;
/// The most the ground around a pool lies below the ground under the fall.
const STEEPEST: i32 = 3;
/// How far beyond the drawn rim the search for it starts.
const OUTSIDE: f32 = 3.0;

thread_local! {
    /// The sculptures over the chunk in hand, reused across calls.
    static PLACED: RefCell<Vec<Placed>> = const { RefCell::new(Vec::new()) };
}

/// Places the waterfalls of floating islands.
#[derive(Debug)]
pub(crate) struct IslandFalls {
    model: Arc<Model>,
    /// The index of the islands' sculpt in the model's sculpts.
    sculpt: usize,
    air: BlockId,
    water: BlockId,
    stone: BlockId,
}

impl IslandFalls {
    /// The hook of `model`'s floating islands; `None` if it has none.
    pub(crate) fn new(
        model: &Arc<Model>,
        resolver: &dyn Resolver,
    ) -> soulgen_core::Result<Option<Self>> {
        let sculpts = model.sculpts();
        let Some(sculpt) = (0..)
            .map_while(|i| sculpts.name(i).map(|n| (i, n)))
            .find_map(|(i, n)| (n == "floating_islands").then_some(i))
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            model: Arc::clone(model),
            sculpt,
            air: resolver.block("minecraft:air")?,
            water: resolver.block("minecraft:water")?,
            stone: resolver.block("minecraft:stone")?,
        }))
    }

    /// The topmost block of column `(x, z)` from `y` down that is not air, if one is above
    /// `low`.
    fn top(&self, chunk: &ChunkData<'_>, x: usize, z: usize, y: i32, low: i32) -> Option<i32> {
        (low..=y)
            .rev()
            .find(|&y| chunk.get(x, y, z).is_some_and(|b| b != self.air))
    }

    /// The waterfall of `lens` if it starts in the chunk.
    fn fall(&self, chunk: &mut ChunkData<'_>, lens: &Lens) {
        let (dx, dz) = direction(lens.fall);
        let [cx, cy, cz] = lens.centre;
        let (high, low) = (
            super::block_f32(cy + 4.0 + lens.dome),
            super::block_f32(cy - lens.depth - 9.0),
        );
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let (lx, lz) = (super::block_f32(cx) - x0, super::block_f32(cz) - z0);
        let inner = |v: i32| (MARGIN..16 - MARGIN).contains(&v);
        let start = super::block_f32(fall_distance(lens) + OUTSIDE);
        // From outside the rim inwards along the waterfall's line: the first column of the
        // island and the one before it, where the water drops.
        let mut drop = None;
        for t in (0..=start).rev() {
            let (x, z) = (lx + dx * t, lz + dz * t);
            if !inner(x) || !inner(z) {
                drop = None;
                continue;
            }
            let (ux, uz) = (to_usize(x), to_usize(z));
            match self.top(chunk, ux, uz, high, low) {
                None => drop = Some((ux, uz)),
                Some(top) => {
                    if let Some(drop) = drop {
                        self.spring(chunk, (ux, uz), top, drop);
                    }
                    return;
                }
            }
        }
    }

    /// A spring on the rim column `rim` with its top at `top`, falling down column `drop`.
    fn spring(
        &self,
        chunk: &mut ChunkData<'_>,
        rim: (usize, usize),
        top: i32,
        drop: (usize, usize),
    ) {
        let spring = top + 1;
        let Some(ground) = self.top(chunk, drop.0, drop.1, spring, chunk.min_y) else {
            return;
        };
        if chunk.get(rim.0, spring, rim.1) != Some(self.air) {
            return;
        }
        if chunk.get(drop.0, ground, drop.1) != Some(self.water) && !self.pool(chunk, drop, ground)
        {
            return;
        }
        chunk.set(rim.0, spring, rim.1, self.water);
        chunk.mark(rim.0, spring, rim.1);
    }

    /// Digs a plunge pool around column `at` whose ground lies at `ground`; whether it did.
    fn pool(&self, chunk: &mut ChunkData<'_>, at: (usize, usize), ground: i32) -> bool {
        let around = |r: i32| {
            (-r..=r).flat_map(move |j| {
                (-r..=r).map(move |i| (to_usize(to_i32(at.0) + i), to_usize(to_i32(at.1) + j)))
            })
        };
        // The pool's level: the lowest ground around it, so its water has rock on every side.
        let mut level = ground;
        for (x, z) in around(2) {
            match self.top(chunk, x, z, ground + 2 * STEEPEST, ground - STEEPEST) {
                Some(top) => level = level.min(top),
                None => return false,
            }
        }
        for (x, z) in around(1) {
            for y in level + 1..=ground + 2 * STEEPEST {
                chunk.set(x, y, z, self.air);
            }
            chunk.set(x, level, z, self.water);
            chunk.set(x, level - 1, z, self.water);
            if chunk.get(x, level - 2, z) == Some(self.air) {
                chunk.set(x, level - 2, z, self.stone);
            }
        }
        true
    }
}

impl Hook for IslandFalls {
    fn step(&self) -> Step {
        Step::Noise
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.radius != 0 {
            return;
        }
        let (x0, z0) = (f64::from(chunk.pos.x * 16), f64::from(chunk.pos.z * 16));
        let area = Bounds {
            x0,
            z0,
            x1: x0 + 16.0,
            z1: z0 + 16.0,
        };
        PLACED.with_borrow_mut(|placed| {
            placed.clear();
            let model: &dyn WorldModel = &*self.model;
            self.model.sculpts().collect(area, model, placed);
            for p in placed.iter().filter(|p| p.sculpt == self.sculpt) {
                let lens = Lens::of(&p.sculpture.params);
                if lens.fall > 0.0 {
                    self.fall(chunk, &lens);
                }
            }
        });
    }
}

fn to_usize(v: i32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// Least drop of a river's waterfall with a cave behind it, blocks.
const CAVE_DROP: f32 = 12.0;
/// How deep a cave reaches back behind its waterfall, columns.
const CAVE_DEPTH: i32 = 6;
/// How far it reaches to either side of the waterfall's line, columns.
const CAVE_SIDE: i32 = 2;
/// How far before and after the waterfall the search for its lip looks, blocks.
const LIP_SEARCH: f64 = 16.0;
/// Columns from the chunk's edge a cave's lip keeps.
const CAVE_MARGIN: i32 = 1;

thread_local! {
    /// The water bodies near the chunk in hand, reused across calls.
    static BODIES: RefCell<WaterBodies> = const {
        RefCell::new(WaterBodies { reaches: Vec::new(), lakes: Vec::new() })
    };
}

/// Waterfall caves (F13): a hollow in the rock behind the curtain of a river's tall waterfall,
/// carved right after the water of rivers is placed. Its floor stays above the plunge pool's
/// water, its roof two blocks below the river's bed; it is carved only where the water falls
/// free from its lip to the pool, so the curtain falls past the cave's mouth and no water runs
/// into it.
#[derive(Debug)]
pub(crate) struct FallCaves {
    model: Arc<Model>,
    sea_level: f32,
    air: BlockId,
    water: BlockId,
}

impl FallCaves {
    /// The caves of `model`'s waterfalls.
    pub(crate) fn new(model: &Arc<Model>, resolver: &dyn Resolver) -> soulgen_core::Result<Self> {
        Ok(Self {
            model: Arc::clone(model),
            sea_level: crate::as_f32(model.sea_level()),
            air: resolver.block("minecraft:air")?,
            water: resolver.block("minecraft:water")?,
        })
    }

    /// The cave behind the waterfall of `reach` at `fall` (`0..1` along it), if its lip lies in
    /// the chunk.
    fn cave(&self, chunk: &mut ChunkData<'_>, reach: &Reach, fall: f64) {
        let p = reach.point(fall);
        let (a, b) = (
            reach.point((fall - 0.01).max(0.0)),
            reach.point((fall + 0.01).min(1.0)),
        );
        let (ux, uz) = (b[0] - a[0], b[1] - a[1]);
        let length = ux.hypot(uz);
        if length <= 0.0 {
            return;
        }
        let u = (ux / length, uz / length);
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let inner = |v: i32| (CAVE_MARGIN..16 - CAVE_MARGIN).contains(&v);
        let column = |s: f64, across: f64| {
            (
                block(p[0] + u.0 * s - u.1 * across) - x0,
                block(p[1] + u.1 * s + u.0 * across) - z0,
            )
        };
        let upper = super::block_f32(reach.level[0]) - 1;
        let lower = super::block_f32(reach.level[1]) - 1;
        // Downstream along the line: the last column with the upper water (the lip) and the
        // next one, open where the water falls.
        let mut previous: Option<(i32, i32)> = None;
        let mut lip = None;
        let mut s = -LIP_SEARCH;
        while s <= LIP_SEARCH && lip.is_none() {
            let here = column(s, 0.0);
            s += 0.5;
            if previous == Some(here) {
                continue;
            }
            if let Some(before) = previous
                && inner(before.0)
                && inner(before.1)
                && inner(here.0)
                && inner(here.1)
                && block_at(chunk, before, upper) == Some(self.water)
                && block_at(chunk, here, upper) == Some(self.air)
            {
                lip = Some((before, s - 0.5));
            }
            previous = Some(here);
        }
        let Some((lip, at)) = lip else {
            return;
        };
        // The curtain falls free into the pool.
        let drop = column(at, 0.0);
        let below = (lower..upper)
            .rev()
            .find(|&y| block_at(chunk, drop, y) != Some(self.air));
        if below.is_none_or(|y| block_at(chunk, drop, y) != Some(self.water)) {
            return;
        }
        let floor = lower + 2;
        let Some(top) = self.roof(chunk, lip, upper) else {
            return;
        };
        if top - floor < 3 {
            return;
        }
        let (depth, side) = (f64::from(CAVE_DEPTH) + 0.5, f64::from(CAVE_SIDE) + 0.5);
        for d in 0..=CAVE_DEPTH {
            for a in -CAVE_SIDE..=CAVE_SIDE {
                let e = (f64::from(a) / side).powi(2) + (f64::from(d) / depth).powi(2);
                let (x, z) = column(at - 1.0 - f64::from(d), f64::from(a));
                if e > 1.0 || !inner(x) || !inner(z) {
                    continue;
                }
                let Some(roof) = self.roof(chunk, (x, z), upper) else {
                    continue;
                };
                let rise = f64::from(top - floor) * (1.0 - e).sqrt();
                let high = roof.min(floor + block(rise.ceil()));
                for y in floor..=high {
                    let here = block_at(chunk, (x, z), y);
                    if here.is_some_and(|b| b != self.air && b != self.water) {
                        chunk.set(to_usize(x), y, to_usize(z), self.air);
                    }
                }
            }
        }
    }

    /// The highest Y a cave may reach in column `(x, z)`: two blocks of rock below its lowest
    /// water reaching up to `upper`, or below its ground where it has none.
    fn roof(&self, chunk: &ChunkData<'_>, (x, z): (i32, i32), upper: i32) -> Option<i32> {
        let mut y = upper + 2;
        while y > chunk.min_y {
            let here = block_at(chunk, (x, z), y)?;
            if here != self.water && here != self.air {
                return Some(y - 2);
            }
            y -= 1;
        }
        None
    }
}

impl Hook for FallCaves {
    fn step(&self) -> Step {
        Step::Noise
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.radius != 0 {
            return;
        }
        let (x0, z0) = (f64::from(chunk.pos.x * 16), f64::from(chunk.pos.z * 16));
        let area = Bounds {
            x0,
            z0,
            x1: x0 + 16.0,
            z1: z0 + 16.0,
        };
        BODIES.with_borrow_mut(|bodies| {
            bodies.reaches.clear();
            bodies.lakes.clear();
            self.model.water_bodies(area, bodies);
            for reach in &bodies.reaches {
                if let Some(fall) = reach.fall
                    && reach.level[0] - reach.level[1] >= CAVE_DROP
                    && reach.level[1] > self.sea_level + 0.5
                {
                    self.cave(chunk, reach, f64::from(fall));
                }
            }
        });
    }
}

/// The block holding coordinate `v`.
fn block(v: f64) -> i32 {
    super::block(v)
}

/// The block of column `(x, z)` (in the chunk) at `y`.
fn block_at(chunk: &ChunkData<'_>, (x, z): (i32, i32), y: i32) -> Option<BlockId> {
    chunk.get(usize::try_from(x).ok()?, y, usize::try_from(z).ok()?)
}
