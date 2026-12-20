//! Cliff faces: the rock of steep walls broken up block by block after the built-in terrain.
//!
//! The terrain is a height field read on a 4-block lattice and interpolated between: a steep
//! wall becomes a row of plane facets, one per lattice cell, its flutes evenly spaced and
//! equally deep, its top edge sharp. This hook reshapes the faces of such walls, whichever
//! landform raised them: each block of a face takes the ground of the wall a few blocks in or
//! out of it ([`REACH`]), by multi-scale noise. Broad buttresses and recesses stand along the
//! wall, now and then a narrow gully cuts into it, a few rock bands stick out as ledges, the
//! face turns gentler or steeper along the wall and its foot bulges out in slumps. Now and
//! then ledge paths run across a wall, benches with a flat tread and headroom above it,
//! descending where the wall runs across their dip: ways down a cliff that is otherwise too
//! steep to walk.
//!
//! What the hook places is the wall's own rock moved a few blocks, so the surface rules paint
//! it as any face; nothing hangs free: a block over air stands out of the wall behind it. Right
//! beside the water of rivers and lakes, as the water hook places it, the rock stays as the
//! terrain made it up to a few blocks above the water, and at the sea up to a few blocks above
//! it, so no water runs out where the hook cut the rock and no ledge spreads a waterfall; the
//! walls of gorges and around waterfalls get their relief above and beside it. Only blocks
//! the height field made change: the hook fills air above the ground and cuts rock below it, so
//! what sculpted wonders cut or raised stays. Every block is a pure function of the seed and the
//! model, so chunks meet without seams.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_config::Config;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::scratch::ColumnOwner;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{gradient2, gradient3};

use super::water::{BANK_BLOCKS, DRY, RING, WaterHook};
use super::{HEIGHT, LATTICE, LATTICE_SHIFT, lattice_point};
use crate::landforms::LandformsConfig;
use crate::model::Model;

soulgen_config::options! {
    /// Cliff faces: the rock of steep walls (mountains, plateaus, mesas, canyons, escarpments,
    /// tepuis) broken up into buttresses, gullies, ledges and slumps instead of evenly
    /// fluted faces, with ledge paths down some of them.
    pub struct CliffFacesOptions {
        /// Whether cliff faces are broken up at all.
        pub enabled: bool = true;
        /// How far buttresses, gullies and ledges reach out of and into a wall, as a factor:
        /// 0 leaves the faces as smooth as the terrain makes them.
        pub relief: f64 = 1.0, 0.0..=1.5;
        /// Share of the cliffs, `0..=1`, in stretches of a few hundred blocks, that ledge paths
        /// cross: shelves with headroom running across the face, ways down for players.
        pub paths: f64 = 0.35, 0.0..=1.0;
    }
}

/// The farthest a face block takes the ground from, in blocks along the slope.
const REACH: f64 = 4.0;
/// Rise per block where faces start to change, and where they change fully.
const MIN_SLOPE: f64 = 1.4;
const FULL_SLOPE: f64 = 2.4;
/// Lattice points the hook reads beyond the chunk's own on each side, so [`BACKING`] around
/// every column stays inside.
const MARGIN: i32 = 2;
/// Lattice points per side the hook reads.
const SIDE_I32: i32 = 16 / LATTICE + 1 + 2 * MARGIN;
const SIDE: usize = SIDE_I32 as usize;
/// The last lattice point index of a side.
const LAST: i32 = SIDE_I32 - 1;
/// How far around a column of water, in blocks along each axis, the rock stays up to
/// [`WATER_KEEP`] above it.
const WATER_REACH: usize = 2;
/// Blocks above the water that stay as well: its surface and the headroom above a river.
const WATER_KEEP: i32 = 2;
/// How far the bench of a ledge path stands out of the face, and how far its headroom cuts
/// in, in blocks: its tread is about both wide.
const SHELF: f64 = 2.0;
const HEADROOM: f64 = 1.5;
/// Blocks of headroom above a tread.
const HEADROOM_BLOCKS: f64 = 3.0;
/// Blocks below a tread over which its bench slopes back into the face.
const BENCH_DEPTH: f64 = 5.0;
/// Rise of ledge paths per block along their dip.
const PATH_DIP: f64 = 0.7;
/// Mean height between the levels of ledge paths on one face, in blocks.
const PATH_SPACING: f64 = 22.0;
/// How far across a face, in blocks either way, a column looks for where its paths meet it.
const PATH_SEARCH: f64 = 8.0;
/// How far a protruding block may stand from the wall behind it, in blocks.
const ANCHOR: f64 = 2.0;
/// How far behind a protruding block the ground must still rise above it, in blocks.
const BACKING: f64 = 1.5 * REACH;

/// The range of a column the faces left as it was.
const UNCHANGED: (i32, i32) = (0, -1);
/// States of the blocks [`Faces::loosen`] looks at: outside the reshaped ranges or air, rock
/// not known to hold yet, rock that holds on to the terrain.
const OUTSIDE: u8 = 0;
const LOOSE_ROCK: u8 = 1;
const HELD: u8 = 2;
/// The six neighbours of a block.
const SIX: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

thread_local! {
    /// The block states and the stack of [`Faces::loosen`], reused across chunks.
    static LOOSE: RefCell<(Vec<u8>, Vec<u32>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// Noises of a face, by their index in [`Faces::seeds`].
const WARP_X: usize = 0;
const WARP_Z: usize = 1;
const BUTTRESS: usize = 2;
const BUTTRESS_FINE: usize = 3;
const GULLY: usize = 4;
const TILT: usize = 5;
const SLUMP: usize = 6;
const PATH_ZONE: usize = 7;
const PATH_BEND: usize = 8;
const PATH: usize = 9;
const BANDS: usize = 10;
const ROUGH: usize = 11;
const NOISES: usize = 12;

/// Breaks up the faces of steep walls.
#[derive(Debug)]
pub(crate) struct Faces {
    model: Arc<Model>,
    owner: ColumnOwner,
    sea_level: i32,
    relief: f64,
    /// The level of the path zone noise above which walls have ledge paths; above 1 none.
    paths: f64,
    /// The direction ledge paths dip towards, as a unit vector.
    dip: [f64; 2],
    seeds: [u64; NOISES],
    /// Where the water of rivers and lakes will stand.
    rivers: WaterHook,
    air: BlockId,
    stone: BlockId,
    water: BlockId,
    lava: BlockId,
}

/// The ground heights of the lattice around a chunk.
struct Lattice {
    /// Lowest lattice point (in lattice units).
    i0: i32,
    j0: i32,
    heights: [f32; SIDE * SIDE],
}

impl Lattice {
    fn read(model: &Model, owner: ColumnOwner, cx: i32, cz: i32) -> Self {
        let (i0, j0) = (
            (cx << 4 >> LATTICE_SHIFT) - MARGIN,
            (cz << 4 >> LATTICE_SHIFT) - MARGIN,
        );
        let mut heights = [0.0; SIDE * SIDE];
        for (k, h) in (0..).zip(heights.iter_mut()) {
            *h = lattice_point(model, owner, [i0 + k % SIDE_I32, j0 + k / SIDE_I32])[HEIGHT];
        }
        Self { i0, j0, heights }
    }

    fn point(&self, i: i32, j: i32) -> f64 {
        let (i, j) = ((i - self.i0).clamp(0, LAST), (j - self.j0).clamp(0, LAST));
        let k = usize::try_from(j * SIDE_I32 + i).unwrap_or(0);
        f64::from(self.heights.get(k).copied().unwrap_or(0.0))
    }

    /// The ground at `(x, z)` (absolute blocks) as the terrain interpolates it.
    fn height(&self, x: f64, z: f64) -> f64 {
        let (u, v) = (x / f64::from(LATTICE), z / f64::from(LATTICE));
        let (fu, fv) = (u.floor(), v.floor());
        let (i, j) = (to_i32(fu), to_i32(fv));
        let (tx, tz) = (u - fu, v - fv);
        let top = self.point(i, j) * (1.0 - tx) + self.point(i + 1, j) * tx;
        let bottom = self.point(i, j + 1) * (1.0 - tx) + self.point(i + 1, j + 1) * tx;
        top * (1.0 - tz) + bottom * tz
    }

    /// The steepest rise per block between neighbouring lattice points of the chunk and the
    /// ones right around it.
    fn steepest(&self) -> f64 {
        let mut most = 0.0_f32;
        let (first, last) = (MARGIN as usize - 1, SIDE - MARGIN as usize);
        for j in first..=last {
            for i in first..=last {
                let h = self.heights[j * SIDE + i];
                if i < last {
                    most = most.max((self.heights[j * SIDE + i + 1] - h).abs());
                }
                if j < last {
                    most = most.max((self.heights[(j + 1) * SIDE + i] - h).abs());
                }
            }
        }
        f64::from(most) / f64::from(LATTICE)
    }

    /// The highest ground of the chunk's own lattice points.
    fn chunk_top(&self) -> f64 {
        let own = MARGIN as usize..SIDE - MARGIN as usize;
        own.clone()
            .flat_map(|j| own.clone().map(move |i| self.heights[j * SIDE + i]))
            .fold(f32::MIN, f32::max)
            .into()
    }
}

/// What a column of a face is made of, computed once for all its blocks.
struct Column {
    x: f64,
    z: f64,
    /// Downhill, as a unit vector.
    down: [f64; 2],
    /// How much it is a face, `0..=1`.
    face: f64,
    /// The ground of the wall as far above and below it as its blocks reach.
    top: f64,
    foot: f64,
    /// Warped position of the column for the noises along the wall.
    warped: [f64; 2],
    /// Displacement of the whole column (buttresses, gullies).
    shift: f64,
    tilt: f64,
    slump: f64,
    /// Ledge paths through the column, `None` outside their zones.
    path: Option<Path>,
}

/// The ledge paths through a column of a face: dipping planes [`PATH_SPACING`] apart, each
/// path where one of them meets the face.
struct Path {
    /// The height of one of the planes at the column.
    plane: f64,
    /// Downhill across the face, as a unit vector, and how much the planes rise per block along
    /// it.
    across: [f64; 2],
    rise: f64,
}

impl Faces {
    /// The faces of `config`'s [`CliffFacesOptions`] on `model`, sharing the per-thread
    /// lattice points of `owner` with its densities; `None` if they stay as they are.
    pub(crate) fn new(
        config: &Config,
        model: &Arc<Model>,
        owner: ColumnOwner,
        seed: WorldSeed,
        resolver: &dyn Resolver,
    ) -> soulgen_core::Result<Option<Self>> {
        let options = config
            .section::<LandformsConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?
            .cliff_faces;
        if !options.enabled || options.relief <= 0.0 && options.paths <= 0.0 {
            return Ok(None);
        }
        let seeds: [u64; NOISES] =
            std::array::from_fn(|i| seed.derive(&format!("terrain.cliff_faces.{i}")));
        let angle =
            f64::from(u32::try_from(seeds[0] % 3600).unwrap_or(0)) / 3600.0 * std::f64::consts::TAU;
        Ok(Some(Self {
            model: Arc::clone(model),
            owner,
            sea_level: model.sea_level(),
            relief: options.relief,
            // The zone noise lies mostly within ±0.5: this covers about the share asked for.
            paths: if options.paths > 0.0 {
                0.45 - 0.9 * options.paths
            } else {
                2.0
            },
            dip: [angle.cos(), angle.sin()],
            seeds,
            rivers: WaterHook::new(model, owner, resolver)?,
            air: resolver.block("minecraft:air")?,
            stone: resolver.block("minecraft:stone")?,
            water: resolver.block("minecraft:water")?,
            lava: resolver.block("minecraft:lava")?,
        }))
    }

    fn noise2(&self, i: usize, x: f64, z: f64, wave: f64) -> f64 {
        gradient2(self.seeds[i], x / wave, z / wave)
    }

    /// The face of the column at `(x, z)`, `None` if it is no face or must stay.
    fn column(&self, lattice: &Lattice, x: i32, z: i32) -> Option<Column> {
        let (fx, fz) = (f64::from(x), f64::from(z));
        let gx = (lattice.height(fx + 1.0, fz) - lattice.height(fx - 1.0, fz)) / 2.0;
        let gz = (lattice.height(fx, fz + 1.0) - lattice.height(fx, fz - 1.0)) / 2.0;
        let slope = gx.hypot(gz);
        if slope < MIN_SLOPE {
            return None;
        }
        let down = [-gx / slope, -gz / slope];
        let warped = [
            fx + 9.0 * self.noise2(WARP_X, fx, fz, 45.0),
            fz + 9.0 * self.noise2(WARP_Z, fx, fz, 45.0),
        ];
        let [wx, wz] = warped;
        // Gullies along the zero lines of a noise: narrow, irregularly spaced, at any angle,
        // now and then.
        let gully = 1.0 - smoothstep(0.0, 0.09, self.noise2(GULLY, wx, wz, 95.0).abs());
        // Broad buttresses and recesses: long coherent faces with only a faint finer relief.
        let shift = 2.2 * self.noise2(BUTTRESS, wx, wz, 48.0)
            + 0.35 * self.noise2(BUTTRESS_FINE, wx, wz, 20.0)
            + 3.5 * gully;
        let path = (self.noise2(PATH_ZONE, fx, fz, 240.0) > self.paths).then(|| {
            // The planes only bend and shift over long distances: across the few blocks of a
            // tread they stay flat.
            let phase =
                fx * self.dip[0] + fz * self.dip[1] + 12.0 * self.noise2(PATH_BEND, fx, fz, 200.0);
            // Downhill over a lattice cell either way, steadier than across the facets.
            let h = |dx: f64, dz: f64| lattice.height(fx + dx, fz + dz);
            let (gx, gz) = (h(4.0, 0.0) - h(-4.0, 0.0), h(0.0, 4.0) - h(0.0, -4.0));
            let across = if gx.hypot(gz) > 0.0 {
                [-gx / gx.hypot(gz), -gz / gx.hypot(gz)]
            } else {
                down
            };
            Path {
                plane: PATH_SPACING * 0.4 * self.noise2(PATH, fx, fz, 260.0) - PATH_DIP * phase,
                across,
                rise: -PATH_DIP * (self.dip[0] * across[0] + self.dip[1] * across[1]),
            }
        });
        let face = smoothstep(MIN_SLOPE, FULL_SLOPE, slope);
        let reach = REACH * face;
        Some(Column {
            x: fx,
            z: fz,
            down,
            face,
            top: lattice.height(fx - reach * down[0], fz - reach * down[1]),
            foot: lattice.height(fx + reach * down[0], fz + reach * down[1]),
            warped,
            shift,
            tilt: 1.6 * self.noise2(TILT, wx, wz, 80.0),
            slump: 0.5 + 0.5 * self.noise2(SLUMP, fx, fz, 40.0),
            path,
        })
    }

    /// How far block `y` of column `c` takes its ground from down the slope (negative: up
    /// it), before the ledge paths.
    fn shift(&self, c: &Column, y: f64) -> f64 {
        let [wx, wz] = c.warped;
        let f = ((y - c.foot) / (c.top - c.foot).max(1.0)).clamp(0.0, 1.0);
        // Rock bands: the crests of a band noise sharpened to a few flat-topped ledges, far
        // apart up the wall and running long along it.
        let bands = (4.0 * (gradient3(self.seeds[BANDS], wx / 90.0, y / 11.0, wz / 90.0) - 0.25))
            .clamp(0.0, 1.0);
        // A faint grain, in patches of a few blocks rather than single blocks.
        let rough = 0.3 * gradient3(self.seeds[ROUGH], c.x / 6.0, y / 5.5, c.z / 6.0);
        let slump = 2.5 * c.slump * (1.0 - f / 0.3).max(0.0);
        (c.shift + c.tilt * (2.0 * f - 1.0) - 1.8 * bands + rough - slump) * self.relief
    }

    /// The level of the ledge path of column `c` on plane `k` (in spacings above `path`'s), and
    /// how wide it runs there, `0..=1`: each path runs along the face in long stretches and
    /// narrows out at their ends. The level is where the plane meets the face straight across
    /// it from the column, the same for every column across the face: the tread lies level.
    fn path_level(&self, lattice: &Lattice, c: &Column, path: &Path, k: f64) -> (f64, f64) {
        let plane = path.plane + k * PATH_SPACING;
        let [ax, az] = path.across;
        let above = |s: f64| lattice.height(c.x + s * ax, c.z + s * az) - plane - s * path.rise;
        let (mut lo, mut hi) = (-PATH_SEARCH, PATH_SEARCH);
        let s = if above(lo) <= 0.0 {
            lo
        } else if above(hi) >= 0.0 {
            hi
        } else {
            for _ in 0..8 {
                let mid = f64::midpoint(lo, hi);
                if above(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            f64::midpoint(lo, hi)
        };
        let [wx, wz] = c.warped;
        let on = gradient3(self.seeds[PATH], wx / 150.0, k * 1.9, wz / 150.0);
        (plane + s * path.rise, smoothstep(-0.25, -0.1, on))
    }

    /// Reshapes the face of column `(lx, lz)`; the blocks it reshaped, if it changed any.
    fn reshape(
        &self,
        chunk: &mut ChunkData<'_>,
        lattice: &Lattice,
        (lx, lz): (usize, usize),
        c: &Column,
        bounds: (i32, f64),
    ) -> Option<(i32, i32)> {
        let here = lattice.height(c.x, c.z);
        let (low, high) = span(c, here, bounds);
        // Whether ground of the height field stands as air at `y`: caves carved it out.
        let carved = |chunk: &ChunkData<'_>, y: i32| {
            f64::from(y) < here && chunk.get(lx, y, lz) == Some(self.air)
        };
        let start = carved(chunk, low - 1);
        let mut changed = false;
        self.walk(lattice, c, (low, high), start, |y, solid, was| {
            let cut = carved(chunk, y);
            if solid != was {
                changed |= self.set(chunk, (lx, lz), y, solid);
            }
            cut
        });
        changed.then_some((low, high))
    }

    /// Walks the blocks `low..=high` of column `c` up, telling `block` for each whether it is
    /// rock in the reshaped face and was in the height field; `block` answers whether caves
    /// carved the block out (`carved` for the one below `low`).
    fn walk(
        &self,
        lattice: &Lattice,
        c: &Column,
        (low, high): (i32, i32),
        carved: bool,
        mut block: impl FnMut(i32, bool, bool) -> bool,
    ) {
        let ground = |d: f64| lattice.height(c.x + d * c.down[0], c.z + d * c.down[1]);
        let here = ground(0.0);
        let behind = ground(-ANCHOR);
        // Ground well inside the wall: low on a narrow tower or spur, which takes no caps.
        let backing = ground(-BACKING);
        // The paths of the planes right around the current block, by the nearest plane.
        let mut paths: Option<(f64, [(f64, f64); 3])> = None;
        let mut solid_below = f64::from(low - 1) < here;
        let mut carved_below = carved;
        for y in low..=high {
            let fy = f64::from(y);
            let mut d = self.shift(c, fy);
            // A ledge path is a bench in the face: a flat tread with headroom cut in above it
            // and rock filled out below it, sloping back into the face further down.
            if let Some(path) = &c.path {
                let k = ((fy - path.plane) / PATH_SPACING).round();
                if paths.is_none_or(|(near, _)| (near - k).abs() > 0.5) {
                    let level = |k| self.path_level(lattice, c, path, k);
                    paths = Some((k, [level(k - 1.0), level(k), level(k + 1.0)]));
                }
                let (level, width) = paths.map_or((0.0, 0.0), |(_, levels)| {
                    levels
                        .into_iter()
                        .min_by(|a, b| (a.0 - fy).abs().total_cmp(&(b.0 - fy).abs()))
                        .unwrap_or((0.0, 0.0))
                });
                let above = fy - level;
                let bench = if (0.0..HEADROOM_BLOCKS).contains(&above) {
                    d.max(HEADROOM)
                } else if (-BENCH_DEPTH..0.0).contains(&above) {
                    d.min(-SHELF * (1.0 - (-above - 1.0) / BENCH_DEPTH))
                } else {
                    d
                };
                d += width * (bench - d);
            }
            let d = d.clamp(-REACH, REACH) * c.face;
            let was = fy < here;
            let mut solid = fy < ground(d);
            // Nothing hangs free: rock over air only right out of the wall behind it, and only
            // out of a wall with rock far behind it; none above ground the caves carved out.
            if solid
                && !was
                && (carved_below || !solid_below && behind <= fy + 1.0 || backing <= fy + 1.0)
            {
                solid = false;
            }
            solid_below = solid;
            carved_below |= block(y, solid, was);
        }
    }

    /// The lowest block of column `(lx, lz)` the hook may change: a few blocks above the sea
    /// and above the water within [`WATER_REACH`] with the `tops` of
    /// [`WaterHook::tops`].
    fn floor(&self, tops: &[i32; RING * RING], (lx, lz): (i32, i32)) -> i32 {
        let ring = |v: i32| usize::try_from(v + to_i32_u(BANK_BLOCKS)).unwrap_or(0);
        let (x, z) = (ring(lx), ring(lz));
        let water = (z - WATER_REACH..=z + WATER_REACH)
            .flat_map(|z| (x - WATER_REACH..=x + WATER_REACH).map(move |x| z * RING + x))
            .filter_map(|k| tops.get(k).copied())
            .fold(DRY, i32::max);
        water.saturating_add(1 + WATER_KEEP).max(self.sea_level + 2)
    }

    /// Fills block `y` of column `(lx, lz)` with stone or cuts it to air, where it is the
    /// terrain's rock or air and no fluid lies beside it; whether it did.
    fn set(
        &self,
        chunk: &mut ChunkData<'_>,
        (lx, lz): (usize, usize),
        y: i32,
        solid: bool,
    ) -> bool {
        let Some(block) = chunk.get(lx, y, lz) else {
            return false;
        };
        if solid {
            if block == self.air {
                chunk.set(lx, y, lz, self.stone);
                return true;
            }
            return false;
        }
        if block == self.air || self.fluid(block) {
            return false;
        }
        let wet = |x: Option<usize>, y: i32, z: Option<usize>| {
            x.zip(z)
                .and_then(|(x, z)| chunk.get(x, y, z))
                .is_some_and(|b| self.fluid(b))
        };
        let (x, z) = (Some(lx), Some(lz));
        if wet(lx.checked_sub(1), y, z)
            || wet(Some(lx + 1), y, z)
            || wet(x, y, lz.checked_sub(1))
            || wet(x, y, Some(lz + 1))
            || wet(x, y + 1, z)
        {
            return false;
        }
        chunk.set(lx, y, lz, self.air);
        true
    }

    /// Cuts the rock of the reshaped `ranges` (per column, `(low, high)`) that no longer holds
    /// on to the terrain around: what the faces left hanging free in the air.
    fn loosen(
        &self,
        chunk: &mut ChunkData<'_>,
        (lattice, tops): (&Lattice, &[i32; RING * RING]),
        ranges: &[(i32, i32); 256],
    ) {
        let Some((y0, y1)) = ranges
            .iter()
            .filter(|r| r.0 <= r.1)
            .fold(None, |acc: Option<(i32, i32)>, r| {
                Some(acc.map_or(*r, |a| (a.0.min(r.0), a.1.max(r.1))))
            })
        else {
            return;
        };
        let layers = usize::try_from(y1 - y0 + 1).unwrap_or(0);
        let air = self.air;
        let index =
            |x: usize, y: i32, z: usize| usize::try_from(y - y0).unwrap_or(0) * 256 + z * 16 + x;
        LOOSE.with_borrow_mut(|(state, stack)| {
            state.clear();
            state.resize(layers * 256, OUTSIDE);
            stack.clear();
            for (k, &(low, high)) in ranges.iter().enumerate() {
                for y in low..=high {
                    if chunk.get(k % 16, y, k / 16).is_some_and(|b| b != air) {
                        state[index(k % 16, y, k / 16)] = LOOSE_ROCK;
                    }
                }
            }
            // The faces of the columns right beyond the chunk's sides, as their chunks shape them.
            let mut far = [None; 64];
            let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
            let mut beyond = |x: i32, y: i32, z: i32| {
                let side = match (x, z) {
                    (-1, _) => z,
                    (16, _) => 16 + z,
                    (_, -1) => 32 + x,
                    _ => 48 + x,
                };
                let face = far.get_mut(usize::try_from(side).unwrap_or(0)).map(|f| {
                    *f.get_or_insert_with(|| self.far_face(lattice, tops, (x0, z0), (x, z)))
                });
                match face.flatten() {
                    Some(face) if (face.low..=face.high).contains(&y) => face.rock(y),
                    _ => f64::from(y) < lattice.height(f64::from(x0 + x), f64::from(z0 + z)),
                }
            };
            // Whether the block beside `(x, y, z)` at `(dx, dy, dz)` is rock that holds.
            let mut holds =
                |state: &[u8], x: usize, y: i32, z: usize, (dx, dy, dz): (i32, i32, i32)| {
                    let (nx, ny, nz) = (to_i32_u(x) + dx, y + dy, to_i32_u(z) + dz);
                    if !(0..16).contains(&nx) || !(0..16).contains(&nz) {
                        return beyond(nx, ny, nz);
                    }
                    let (ux, uz) = (
                        usize::try_from(nx).unwrap_or(0),
                        usize::try_from(nz).unwrap_or(0),
                    );
                    if (y0..=y1).contains(&ny) {
                        match state[index(ux, ny, uz)] {
                            HELD => return true,
                            LOOSE_ROCK => return false,
                            _ => {}
                        }
                    }
                    let (low, high) = ranges[uz * 16 + ux];
                    !(low..=high).contains(&ny) && chunk.get(ux, ny, uz).is_some_and(|b| b != air)
                };
            for y in y0..=y1 {
                for k in 0..256 {
                    let (x, z) = (k % 16, k / 16);
                    let i = index(x, y, z);
                    if state[i] == LOOSE_ROCK && SIX.iter().any(|&s| holds(state, x, y, z, s)) {
                        state[i] = HELD;
                        stack.push(u32::try_from(i).unwrap_or(0));
                    }
                }
            }
            while let Some(i) = stack.pop() {
                let i = usize::try_from(i).unwrap_or(0);
                let (x, z, y) = (i % 16, i / 16 % 16, y0 + to_i32_u(i / 256));
                for (dx, dy, dz) in SIX {
                    let ny = y + dy;
                    let (Ok(nx), Ok(nz)) = (
                        usize::try_from(to_i32_u(x) + dx),
                        usize::try_from(to_i32_u(z) + dz),
                    ) else {
                        continue;
                    };
                    if nx >= 16 || nz >= 16 || !(y0..=y1).contains(&ny) {
                        continue;
                    }
                    let j = index(nx, ny, nz);
                    if state[j] == LOOSE_ROCK {
                        state[j] = HELD;
                        stack.push(u32::try_from(j).unwrap_or(0));
                    }
                }
            }
            for (i, &s) in state.iter().enumerate() {
                if s == LOOSE_ROCK {
                    let y = y0 + to_i32_u(i / 256);
                    chunk.set(i % 16, y, i / 16 % 16, air);
                }
            }
        });
    }

    /// The face of column `(x, z)` (chunk coordinates, beyond the chunk at `(x0, z0)`) as its
    /// own chunk reshapes it, without the caves it cannot see; `None` if it is no face.
    fn far_face(
        &self,
        lattice: &Lattice,
        tops: &[i32; RING * RING],
        (x0, z0): (i32, i32),
        (x, z): (i32, i32),
    ) -> Option<FarFace> {
        let c = self.column(lattice, x0 + x, z0 + z)?;
        let here = lattice.height(c.x, c.z);
        let (low, high) = span(&c, here, (self.floor(tops, (x, z)), f64::INFINITY));
        let high = high.min(low + 255);
        let mut face = FarFace {
            low,
            high,
            rock: [0; 4],
        };
        self.walk(lattice, &c, (low, high), false, |y, solid, _| {
            let bit = usize::try_from(y - low).unwrap_or(0);
            if let Some(w) = face.rock.get_mut(bit / 64) {
                *w |= u64::from(solid) << (bit % 64);
            }
            false
        });
        Some(face)
    }

    fn fluid(&self, block: BlockId) -> bool {
        block == self.water || block == self.lava
    }
}

impl Hook for Faces {
    fn step(&self) -> Step {
        Step::Noise
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        if chunk.radius != 0 {
            return;
        }
        let lattice = Lattice::read(&self.model, self.owner, chunk.pos.x, chunk.pos.z);
        if lattice.steepest() < MIN_SLOPE {
            return;
        }
        let cap = lattice.chunk_top();
        let tops = self.rivers.tops(chunk);
        let mut ranges = [UNCHANGED; 256];
        for lz in 0..16 {
            for lx in 0..16 {
                let (x, z) = (
                    chunk.pos.x * 16 + to_i32_u(lx),
                    chunk.pos.z * 16 + to_i32_u(lz),
                );
                if let Some(c) = self.column(&lattice, x, z)
                    && let Some(range) = self.reshape(
                        chunk,
                        &lattice,
                        (lx, lz),
                        &c,
                        (self.floor(&tops, (to_i32_u(lx), to_i32_u(lz))), cap),
                    )
                {
                    ranges[lz * 16 + lx] = range;
                }
            }
        }
        self.loosen(chunk, (&lattice, &tops), &ranges);
    }
}

/// The blocks `low..=high` of a face column that [`Faces::walk`] reshapes, with `foot` and the
/// top of the wall clamped to `bounds` (the lowest block the hook may change, the highest
/// ground of the chunk).
fn span(c: &Column, here: f64, (floor, cap): (i32, f64)) -> (i32, i32) {
    let low = to_i32(c.foot.min(here).floor()).max(floor);
    (low, to_i32(c.top.max(here).min(cap).ceil()))
}

/// The reshaped face of a column beyond the chunk's sides, as its own chunk makes it.
#[derive(Debug, Clone, Copy)]
struct FarFace {
    low: i32,
    high: i32,
    /// Bit `y - low`: whether block `y` is rock.
    rock: [u64; 4],
}

impl FarFace {
    fn rock(&self, y: i32) -> bool {
        let bit = usize::try_from(y - self.low).unwrap_or(0);
        self.rock
            .get(bit / 64)
            .is_some_and(|w| w >> (bit % 64) & 1 == 1)
    }
}

fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lattice coordinates and block heights, far inside i32"
)]
fn to_i32(v: f64) -> i32 {
    v as i32
}

fn to_i32_u(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use soulgen_config::DEFAULT_PRESET;
    use soulgen_core::block::BiomeId;
    use soulgen_core::headless::OwnedChunk;
    use soulgen_core::pos::ChunkPos;

    use super::*;

    const AIR: u32 = 0;
    const STONE: u32 = 1;

    struct Ids;

    impl Resolver for Ids {
        fn block(&self, state: &str) -> soulgen_core::Result<BlockId> {
            Ok(BlockId(match state {
                "minecraft:air" => AIR,
                "minecraft:stone" => STONE,
                "minecraft:water" => 2,
                _ => 3,
            }))
        }

        fn biome(&self, _: &str) -> soulgen_core::Result<BiomeId> {
            Ok(BiomeId(0))
        }
    }

    /// The chunk at `pos` as the built-in terrain makes it from the lattice, with the top
    /// `carved` blocks of the ground cut out as caves may, before and after the faces.
    fn faced(faces: &Faces, pos: ChunkPos, carved: i32) -> (OwnedChunk, OwnedChunk) {
        let lattice = Lattice::read(&faces.model, faces.owner, pos.x, pos.z);
        let mut chunk = OwnedChunk::new(pos, -64, 384, AIR, 0);
        let mut data = chunk.data();
        for z in 0..16 {
            for x in 0..16 {
                let (bx, bz) = (pos.x * 16 + to_i32_u(x), pos.z * 16 + to_i32_u(z));
                let height = lattice.height(f64::from(bx), f64::from(bz));
                for y in -64..to_i32(height.ceil()) - carved {
                    data.set(x, y, z, BlockId(STONE));
                }
            }
        }
        let mut after = chunk.clone();
        faces.run(&mut after.data());
        (chunk, after)
    }

    /// A steep wall (an escarpment's scarp, seed `soulgen`) changes, without a block standing
    /// free in the air; flat land stays as it is.
    #[test]
    fn faces_break_up_steep_walls_and_leave_flat_land() {
        let config = crate::config::schema()
            .resolve(DEFAULT_PRESET, None)
            .unwrap();
        let seed = WorldSeed::new(-2_022_051_715);
        let model = Arc::new(Model::new(&config, seed).unwrap());
        let faces = Faces::new(&config, &model, ColumnOwner::unique(), seed, &Ids)
            .unwrap()
            .unwrap();
        let (before, mut after) = faced(&faces, ChunkPos { x: 38, z: -300 }, 0);
        let changed = before
            .blocks
            .iter()
            .zip(&after.blocks)
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 100, "only {changed} blocks of the wall changed");
        let data = after.data();
        let air = |x: usize, y: i32, z: usize| data.get(x, y, z).is_none_or(|b| b.0 == AIR);
        for y in 64..200 {
            for z in 1..15 {
                for x in 1..15 {
                    let free = !air(x, y, z)
                        && [(x - 1, y, z), (x + 1, y, z), (x, y - 1, z), (x, y + 1, z)]
                            .into_iter()
                            .chain([(x, y, z - 1), (x, y, z + 1)])
                            .all(|(x, y, z)| air(x, y, z));
                    assert!(!free, "a block stands free at {x} {y} {z}");
                }
            }
        }
        let (before, after) = faced(&faces, ChunkPos { x: -32, z: -375 }, 0);
        assert_eq!(before.blocks, after.blocks);
    }

    /// Where caves carved the top of a wall away (seed `soulgen`, -14023 -11051), the
    /// faces stack no rock on the air left where the height field has ground: no block stands
    /// free in the air, also not right at the chunk's sides, where the rock beyond them is the
    /// height field's.
    #[test]
    fn faces_build_nothing_on_carved_ground() {
        let config = crate::config::schema()
            .resolve(DEFAULT_PRESET, None)
            .unwrap();
        let seed = WorldSeed::new(-2_022_051_715);
        let model = Arc::new(Model::new(&config, seed).unwrap());
        let faces = Faces::new(&config, &model, ColumnOwner::unique(), seed, &Ids)
            .unwrap()
            .unwrap();
        let (cx, cz) = (-877, -691);
        let mut chunks: Vec<OwnedChunk> = (-1..=1)
            .flat_map(|dz| {
                (-1..=1).map(move |dx| ChunkPos {
                    x: cx + dx,
                    z: cz + dz,
                })
            })
            .map(|pos| faced(&faces, pos, 5).1)
            .collect();
        let data: Vec<_> = chunks.iter_mut().map(OwnedChunk::data).collect();
        let air = |x: i32, y: i32, z: i32| {
            let chunk = (z.div_euclid(16) + 1) * 3 + x.div_euclid(16) + 1;
            let (lx, lz) = (
                x.rem_euclid(16).cast_unsigned(),
                z.rem_euclid(16).cast_unsigned(),
            );
            data[usize::try_from(chunk).unwrap()]
                .get(lx as usize, y, lz as usize)
                .is_none_or(|b| b.0 == AIR)
        };
        for y in 64..200 {
            for z in -1..=16 {
                for x in -1..=16 {
                    let free = !air(x, y, z)
                        && SIX.iter().all(|&(dx, dy, dz)| air(x + dx, y + dy, z + dz));
                    assert!(!free, "a block stands free at {x} {y} {z}");
                }
            }
        }
    }

    /// The wall a river falls down (seed `soulgen`, 16776 -5126) changes too, but no block
    /// right beside the water or the air above it.
    #[test]
    fn faces_shape_waterfall_walls_but_not_beside_the_water() {
        let config = crate::config::schema()
            .resolve(DEFAULT_PRESET, None)
            .unwrap();
        let seed = WorldSeed::new(-2_022_051_715);
        let model = Arc::new(Model::new(&config, seed).unwrap());
        let faces = Faces::new(&config, &model, ColumnOwner::unique(), seed, &Ids)
            .unwrap()
            .unwrap();
        let (mut before, mut after) = faced(&faces, ChunkPos { x: 1048, z: -321 }, 0);
        let tops = faces.rivers.tops(&before.data());
        let reach = to_i32_u(WATER_REACH);
        let (mut changed, mut wet) = (0, 0);
        let (before, after) = (before.data(), after.data());
        for z in 0..16 {
            for x in 0..16 {
                let water = (-reach..=reach)
                    .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
                    .filter_map(|(dx, dz)| {
                        let (i, j) = (
                            to_i32_u(x + BANK_BLOCKS) + dx,
                            to_i32_u(z + BANK_BLOCKS) + dz,
                        );
                        tops.get(usize::try_from(j * to_i32_u(RING) + i).ok()?)
                            .copied()
                    })
                    .fold(DRY, i32::max);
                if water > DRY {
                    wet += 1;
                }
                for y in -64..320 {
                    if before.get(x, y, z) != after.get(x, y, z) {
                        changed += 1;
                        assert!(
                            y > water + WATER_KEEP,
                            "{x} {y} {z} changed beside water at {water}"
                        );
                    }
                }
            }
        }
        assert!(wet > 10, "only {wet} columns lie by the water");
        assert!(changed > 100, "only {changed} blocks of the wall changed");
    }
}
