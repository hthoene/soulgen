//! The drainage plan of one continent: a coarse lattice over its land, filled by a priority
//! flood (Barnes, Lehman, Mulla 2014: "Priority-Flood: An optimal depression-filling and
//! watershed-labeling algorithm"), flow accumulated from rainfall, rivers incised by an
//! implicit stream-power step (Braun, Willett 2013), and again flooded on the incised land.
//! The result per node: whether it is sea, land, river or lake, where its water goes, and the
//! water level, width, depth and Strahler order of its river.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use soulgen_core::role::{Bounds, Lake, Land, WaterBodies};
use soulgen_noise::hash::{at2, mix64, unit};

use courses::SHIFT_UNITS;

mod courses;
mod mouths;

pub(super) use mouths::Mouth;

/// The most nodes along each side of a plan: larger continents get a coarser lattice.
const MAX_SIDE_NODES: f64 = 384.0;
/// How far a node may move from its lattice point, in spacings: river courses do not follow
/// the lattice's rows and diagonals.
pub(super) const JITTER: f64 = 0.3;
/// Water level of a river below the incised land at its node, blocks: the height of its banks.
const FREEBOARD_BLOCKS: f32 = 1.0;
/// Where along a river's reach the ground is sampled for its water level, `0..1`.
const REACH_SAMPLES: [f64; 3] = [0.25, 0.5, 0.75];
/// How far a lake may stand above the lowest ground sampled around it, in blocks: low notches
/// in its shore get a bank that high.
const LAKE_DAM_BLOCKS: f32 = 2.0;
/// Where between a lake's node and a dry neighbour the ground is sampled for the lake's
/// level, `0..1`: where its shore and the bank holding it lie.
const SHORE_SAMPLES: [f64; 2] = [0.5, 0.8];
/// Neighbours of a node: `(dx, dz)` by direction.
const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
/// No receiver: sea nodes and nodes outside the continent.
const NONE: u8 = u8::MAX;
/// How many times more water the river a stream joins must carry for its valley to hang.
const HANGING_FLOW: f32 = 6.0;
/// Salt of the hashes choosing hanging valleys.
const HANGING_SALT: u64 = 0x6861_6e67_696e_6721;

/// What a node of the lattice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Kind {
    /// Sea, or land of another cell: where water leaves the continent.
    #[default]
    Sea,
    /// Land without a river.
    Land,
    /// Land with a river flowing to the receiver.
    River,
    /// A lake's water.
    Lake,
}

/// One lattice node of a plan (12 bytes).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Node {
    /// Water level: of the river at a river node, of the lake at a lake node, else unused.
    pub(super) level: f32,
    /// Direction of the receiver ([`DIRS`]), [`NONE`] for sea nodes.
    down: u8,
    pub(super) kind: Kind,
    /// Strahler order of a river node.
    pub(super) order: u8,
    /// Channel width, quarter blocks.
    width: u8,
    /// Channel depth, eighth blocks.
    depth: u8,
    /// Direction of the river node upstream with the most flow ([`DIRS`]), [`NONE`] if none.
    up: u8,
    /// Where along the reach to the receiver the first waterfall lies, in 254ths of the reach
    /// after 1; 0 where the water descends evenly (it drops no more than the waterfall
    /// threshold).
    fall: u8,
    /// In how many falls the water drops from the first waterfall on ([`Reach::steps`]).
    steps: u8,
}

impl Node {
    /// Channel width, blocks.
    pub(super) fn width(self) -> f32 {
        f32::from(self.width) * 0.25
    }

    /// Channel depth, blocks.
    pub(super) fn depth(self) -> f32 {
        f32::from(self.depth) * 0.125
    }

    /// Where along the reach to the receiver the first waterfall lies (`0..=1`) and in how
    /// many falls the water drops; `None` where it descends evenly.
    pub(super) fn fall(self) -> Option<(f32, u8)> {
        (self.fall != 0).then(|| (f32::from(self.fall - 1) / 254.0, self.steps))
    }

    /// Sets the first waterfall to `at` along the reach (`0..=1`), dropping in `steps` falls.
    pub(super) fn set_fall(&mut self, at: f32, steps: u8) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share in 0..=1 in 254ths"
        )]
        let at = (at.clamp(0.0, 1.0) * 254.0).round() as u8;
        self.fall = at + 1;
        self.steps = steps.max(1);
    }
}

/// What the plan of a continent is computed with: from the configuration, once per world.
#[derive(Debug, Clone, Copy)]
pub(super) struct Settings {
    pub(super) seed: u64,
    pub(super) sea_level: f32,
    pub(super) spacing: f64,
    pub(super) source_area_km2: f32,
    pub(super) big_river_area_km2: f32,
    pub(super) width: [f32; 2],
    pub(super) depth: [f32; 2],
    pub(super) erosion: f32,
    pub(super) max_incision: f32,
    pub(super) waterfall_drop: f32,
    pub(super) min_lake_depth: f32,
    pub(super) min_lake_area_km2: f32,
    pub(super) max_breach: f32,
    pub(super) meander: f32,
    pub(super) estuary: f32,
    pub(super) pool: f32,
    pub(super) valley_slope: f32,
    pub(super) forms: Forms,
}

/// How often rivers take their special shapes: shares `0..=1` from the configuration.
#[derive(Debug, Clone, Copy)]
pub(super) struct Forms {
    /// Height of each step of a terraced cascade, blocks.
    pub(super) cascade_step: f32,
    pub(super) cascades: f32,
    pub(super) hanging_valleys: f32,
    pub(super) islands: f32,
    pub(super) braided: f32,
    pub(super) oxbows: f32,
    pub(super) deltas: f32,
}

/// The drainage of one continent cell. Memory: 12 bytes per node, at most
/// [`MAX_SIDE_NODES`]² nodes (about 1.7 MiB); a default continent has about 30 000 (360 KiB).
#[derive(Debug)]
pub(super) struct Plan {
    /// Lattice index of node 0 along X and Z.
    gx0: i32,
    gz0: i32,
    width: usize,
    depth: usize,
    /// Blocks between lattice points.
    pub(super) spacing: f64,
    seed: u64,
    sea_level: f32,
    /// How rivers swing and widen: [`Settings::meander`], `estuary`, `pool`.
    meander: f32,
    estuary: f32,
    pool: f32,
    valley_slope: f32,
    forms: Forms,
    nodes: Box<[Node]>,
    /// How far each river node is moved to smooth its river's course, spacings /
    /// [`SHIFT_UNITS`] (empty before rivers are known).
    shifts: Box<[[i8; 2]]>,
    lakes: Box<[Lake]>,
    /// The reaches taking rivers on to the open sea.
    mouths: Box<[Mouth]>,
    /// See [`Plan::extent`].
    extent: f64,
}

impl Plan {
    /// The plan of the land of `cell`, `None` if the cell has none.
    pub(super) fn compute(cell: [i32; 2], land: &dyn Land, s: &Settings) -> Option<Self> {
        let bounds = land.land_bounds(cell)?;
        let extent = (bounds.x1 - bounds.x0).max(bounds.z1 - bounds.z0);
        let spacing = s.spacing * (extent / (s.spacing * MAX_SIDE_NODES)).ceil().max(1.0);
        // One node of sea beyond the land on every side.
        let index = |v: f64| to_i32((v / spacing).floor());
        let (gx0, gz0) = (index(bounds.x0) - 1, index(bounds.z0) - 1);
        let width = usize::try_from(index(bounds.x1) + 2 - gx0).ok()?;
        let depth = usize::try_from(index(bounds.z1) + 2 - gz0).ok()?;
        let mut plan = Self {
            gx0,
            gz0,
            width,
            depth,
            spacing,
            seed: s.seed,
            sea_level: s.sea_level,
            meander: s.meander,
            estuary: s.estuary,
            pool: s.pool,
            valley_slope: s.valley_slope,
            forms: s.forms,
            nodes: Box::default(),
            shifts: Box::default(),
            lakes: Box::default(),
            mouths: Box::default(),
            extent: 0.0,
        };
        let terrain = plan.sample(cell, land, s);
        let first = plan.flood(&terrain.ground, &terrain.land);
        let (breached, lakes) = plan.breach(&terrain.ground, &first, s);
        let flow = accumulate(&plan, &first, &terrain.rain);
        let incised = plan.incise(&breached, &lakes, &first, &flow, s);
        let mut second = plan.flood(&incised, &terrain.land);
        let flow = accumulate(&plan, &second, &terrain.rain);
        let ups = plan.smooth_courses(&second, &flow, s);
        plan.lower_to_reaches(land, &incised, &mut second, &flow, s);
        plan.assemble(land, &incised, &second, (&flow, &ups), s);
        plan.place_falls();
        plan.extent = plan.course_extent();
        plan.mouths = plan.open_mouths(land);
        Some(plan)
    }

    /// Moves the first waterfall of node `k`'s reach to `at` (`0..=1`), dropping in `steps`
    /// falls.
    pub(super) fn settle_fall(&mut self, k: usize, at: f32, steps: u8) {
        if let Some(node) = self.nodes.get_mut(k) {
            node.set_fall(at, steps);
        }
    }

    /// Lattice size, `(width, depth)` in nodes.
    pub(super) fn size(&self) -> (usize, usize) {
        (self.width, self.depth)
    }

    /// The node at lattice position `(i, j)` of the plan, if inside.
    pub(super) fn node(&self, i: i32, j: i32) -> Option<(usize, Node)> {
        let k = self.index(i, j)?;
        self.nodes.get(k).map(|n| (k, *n))
    }

    /// The nodes of row `j` from column `i0` to `i1` (clamped to the plan), and the index of
    /// the first.
    pub(super) fn row(&self, j: i32, i0: i32, i1: i32) -> (usize, &[Node]) {
        let Ok(j) = usize::try_from(j) else {
            return (0, &[]);
        };
        let clamp = |i: i32| usize::try_from(i.max(0)).unwrap_or(0).min(self.width);
        let (i0, i1) = (clamp(i0), clamp(i1.saturating_add(1)));
        if j >= self.depth || i0 >= i1 {
            return (0, &[]);
        }
        let start = j * self.width + i0;
        (
            start,
            self.nodes.get(start..start + (i1 - i0)).unwrap_or(&[]),
        )
    }

    /// Node `k`.
    #[cfg(test)]
    pub(super) fn node_at(&self, k: usize) -> Option<Node> {
        self.nodes.get(k).copied()
    }

    /// How much wider rivers get at the sea, as a share of their width.
    pub(super) fn estuary(&self) -> f32 {
        self.estuary
    }

    /// The farthest any river's course runs from its upstream node, blocks.
    pub(super) fn extent(&self) -> f64 {
        self.extent
    }

    /// The outlets and delta arms taking rivers on to the open sea.
    pub(super) fn mouths(&self) -> &[Mouth] {
        &self.mouths
    }

    /// The sea's level.
    pub(super) fn sea_level(&self) -> f32 {
        self.sea_level
    }

    /// Bytes the plan holds.
    #[cfg(test)]
    pub(super) fn memory(&self) -> usize {
        size_of::<Self>()
            + self.nodes.len() * size_of::<Node>()
            + self.lakes.len() * size_of::<Lake>()
            + self.mouths.len() * size_of::<Mouth>()
            + self.shifts.len() * size_of::<[i8; 2]>()
    }

    /// The plan's lattice position at or below block `(x, z)`.
    pub(super) fn locate(&self, x: f64, z: f64) -> (i32, i32) {
        (
            to_i32((x / self.spacing - 0.5).floor()) - self.gx0,
            to_i32((z / self.spacing - 0.5).floor()) - self.gz0,
        )
    }

    /// Block position of node `k`: its lattice point moved by its jitter.
    pub(super) fn position(&self, k: usize) -> [f64; 2] {
        let (i, j) = (k % self.width.max(1), k / self.width.max(1));
        self.position_at(
            i32::try_from(i).unwrap_or(i32::MAX),
            i32::try_from(j).unwrap_or(i32::MAX),
        )
    }

    /// Block position of the node at lattice position `(i, j)` of the plan.
    pub(super) fn position_at(&self, i: i32, j: i32) -> [f64; 2] {
        let gx = self.gx0.saturating_add(i);
        let gz = self.gz0.saturating_add(j);
        let h = at2(self.seed, gx, gz);
        let jx = JITTER * (2.0 * unit(h) - 1.0);
        let jz = JITTER * (2.0 * unit(mix64(h)) - 1.0);
        let [sx, sz] = self
            .index(i, j)
            .and_then(|k| self.shifts.get(k))
            .map_or([0.0; 2], |s| s.map(|v| f64::from(v) / SHIFT_UNITS));
        [
            (f64::from(gx) + 0.5 + jx + sx) * self.spacing,
            (f64::from(gz) + 0.5 + jz + sz) * self.spacing,
        ]
    }

    /// The lattice position of the receiver of `node` at `(i, j)` and its water level (the
    /// sea's at sea nodes).
    pub(super) fn receiver_at(&self, i: i32, j: i32, node: Node) -> Option<(i32, i32, f32)> {
        let &(dx, dz) = DIRS.get(usize::from(node.down))?;
        let (ri, rj) = (i + dx, j + dz);
        let level = match self.nodes.get(self.index(ri, rj)?)? {
            n if n.kind == Kind::Sea => self.sea_level,
            n => n.level,
        };
        Some((ri, rj, level))
    }

    /// The receiver of node `k` and its water level (the sea's at sea nodes).
    pub(super) fn receiver(&self, k: usize) -> Option<(usize, f32)> {
        let node = self.nodes.get(k)?;
        let r = self.neighbour(k, node.down)?;
        let level = match self.nodes.get(r)? {
            n if n.kind == Kind::Sea => self.sea_level,
            n => n.level,
        };
        Some((r, level))
    }

    /// The reaches and lakes of the plan reaching into `area`, appended to `out`.
    pub(super) fn water_bodies(&self, area: Bounds, out: &mut WaterBodies) {
        // A reach runs at most this far from its upstream node, with half its channel.
        let pad = self.extent + f64::from(u8::MAX) * 0.125 * (1.0 + f64::from(self.estuary));
        let (i0, j0) = self.locate(area.x0 - pad, area.z0 - pad);
        let (i1, j1) = self.locate(area.x1 + pad, area.z1 + pad);
        for j in j0..=j1 + 1 {
            let (first, row) = self.row(j, i0, i1 + 1);
            let i0 = i32::try_from(first % self.width.max(1)).unwrap_or(0);
            for (i, node) in (i0..).zip(row) {
                if node.kind != Kind::River {
                    continue;
                }
                let Some(reach) = self.reach_at(i, j, *node) else {
                    continue;
                };
                let near = reach.reach_blocks();
                if reach.course().bounds.grown(near).overlaps(&area) {
                    out.reaches.push(reach);
                }
            }
        }
        for mouth in &self.mouths {
            let near = mouth.reach.reach_blocks();
            if mouth.course.bounds.grown(near).overlaps(&area) {
                out.reaches.push(mouth.reach);
            }
        }
        out.lakes
            .extend(self.lakes.iter().filter(|l| l.bounds.overlaps(&area)));
    }

    /// Whether a river or lake node lies within `radius` blocks of `[x, z]`.
    pub(super) fn water_near(&self, [x, z]: [f64; 2], radius: f64) -> bool {
        let (i, j) = self.locate(x, z);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "radii of a few lattice spacings"
        )]
        let n = (radius / self.spacing).ceil().clamp(0.0, 64.0) as i32 + 1;
        (j - n..=j + n).any(|nj| {
            let (first, row) = self.row(nj, i - n, i + n);
            let i0 = to_i32_usize(first % self.width.max(1));
            (i0..).zip(row).any(|(ni, node)| {
                matches!(node.kind, Kind::River | Kind::Lake) && {
                    let [px, pz] = self.position_at(ni, nj);
                    (px - x) * (px - x) + (pz - z) * (pz - z) < radius * radius
                }
            })
        })
    }

    /// A number in `0..1` of node `k` for the choice `salt`, the same in every run.
    pub(super) fn chance(&self, k: usize, salt: u64) -> f32 {
        let (i, j) = (k % self.width.max(1), k / self.width.max(1));
        let (i, j) = (to_i32_usize(i), to_i32_usize(j));
        crate::to_f32(unit(at2(self.seed ^ salt, self.gx0 + i, self.gz0 + j)))
    }

    fn index(&self, i: i32, j: i32) -> Option<usize> {
        let (i, j) = (usize::try_from(i).ok()?, usize::try_from(j).ok()?);
        (i < self.width && j < self.depth).then_some(j * self.width + i)
    }

    /// The neighbour of node `k` in direction `dir`, if inside.
    fn neighbour(&self, k: usize, dir: u8) -> Option<usize> {
        let &(dx, dz) = DIRS.get(usize::from(dir))?;
        let i = i32::try_from(k % self.width.max(1)).ok()?;
        let j = i32::try_from(k / self.width.max(1)).ok()?;
        self.index(i + dx, j + dz)
    }

    fn len(&self) -> usize {
        self.width * self.depth
    }

    /// Ground, rainfall and which nodes are this cell's land.
    fn sample(&self, cell: [i32; 2], land: &dyn Land, s: &Settings) -> Terrain {
        let n = self.len();
        let mut terrain = Terrain {
            ground: vec![s.sea_level; n],
            land: vec![false; n],
            rain: vec![0.0; n],
        };
        let mut hollow = vec![false; n];
        let node_km2 = crate::to_f32(self.spacing * self.spacing * 1e-6);
        let nodes = terrain
            .ground
            .iter_mut()
            .zip(&mut terrain.land)
            .zip(&mut terrain.rain);
        for (k, ((ground, is_land), rain)) in nodes.enumerate() {
            let (i, j) = (k % self.width, k / self.width);
            if i == 0 || j == 0 || i + 1 == self.width || j + 1 == self.depth {
                continue;
            }
            let [x, z] = self.position(k);
            let (at, height) = land.column(x, z);
            if at.continent.cell != cell {
                continue;
            }
            *ground = height;
            hollow[k] = height <= s.sea_level;
            *is_land = !hollow[k];
            // Dry land gets a third of the average rain, wet land 1.7 times.
            let wet = f32::midpoint(at.climate.humidity.clamp(-1.0, 1.0), 1.0);
            *rain = node_km2 * (0.3 + 1.4 * wet);
        }
        self.drain_hollows(&mut terrain, &hollow, s);
        terrain
    }

    /// Priority flood from the sea over `ground`: each land node's receiver is the node the
    /// flood reached it from, so water runs downhill and across filled depressions to the sea.
    fn flood(&self, ground: &[f32], land: &[bool]) -> Flood {
        let n = self.len();
        let mut flood = Flood {
            filled: ground.to_vec(),
            down: vec![NONE; n],
            order: Vec::with_capacity(n),
        };
        let mut done: Vec<bool> = land.iter().map(|l| !l).collect();
        let mut heap = BinaryHeap::new();
        let mut pits = VecDeque::new();
        for (k, (&height, &dry)) in ground.iter().zip(&done).enumerate() {
            let shore = dry
                && (0..8).any(|d| {
                    self.neighbour(k, d)
                        .is_some_and(|nb| land.get(nb).copied().unwrap_or(false))
                });
            if shore {
                heap.push(Reverse((order_key(height), k)));
            }
        }
        while let Some(c) = pits
            .pop_front()
            .or_else(|| heap.pop().map(|Reverse((_, c))| c))
        {
            if land.get(c).copied().unwrap_or(false) {
                flood.order.push(c);
            }
            let level = flood.filled[c];
            for dir in 0..8_u8 {
                let Some(nb) = self.neighbour(c, dir) else {
                    continue;
                };
                if done[nb] {
                    continue;
                }
                done[nb] = true;
                flood.down[nb] = (dir + 4) % 8;
                if ground[nb] <= level {
                    flood.filled[nb] = level;
                    pits.push_back(nb);
                } else {
                    heap.push(Reverse((order_key(ground[nb]), nb)));
                }
            }
        }
        flood
    }

    /// The depressions `flood` filled: those large and deep enough stay lakes (`true` in the
    /// second result), the others are breached: a channel is cut from their bottom through
    /// their outlet until the land falls below it, so their water runs off as a river. A
    /// depression deeper than the deepest breach stays a lake however small it is.
    fn breach(&self, ground: &[f32], flood: &Flood, s: &Settings) -> (Vec<f32>, Vec<bool>) {
        let n = self.len();
        let filled = |k: usize| flood.filled[k] - ground[k] > 0.01;
        let mut keep = vec![false; n];
        let mut seen = vec![false; n];
        let (mut stack, mut members) = (Vec::new(), Vec::new());
        let node_km2 = crate::to_f32(self.spacing * self.spacing * 1e-6);
        for start in 0..n {
            if seen[start] || !filled(start) {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            members.clear();
            let mut bottom = ground[start];
            while let Some(c) = stack.pop() {
                members.push(c);
                bottom = bottom.min(ground[c]);
                for dir in 0..8 {
                    if let Some(nb) = self.neighbour(c, dir)
                        && !seen[nb]
                        && filled(nb)
                    {
                        seen[nb] = true;
                        stack.push(nb);
                    }
                }
            }
            let depth = flood.filled[start] - bottom;
            let area = node_km2 * crate::as_f32(i32::try_from(members.len()).unwrap_or(i32::MAX));
            let lake =
                (area >= s.min_lake_area_km2 && depth >= s.min_lake_depth) || depth > s.max_breach;
            for &k in &members {
                keep[k] = lake;
            }
        }
        // The lowest ground upstream of each node, lakes counting with their surface.
        let mut low: Vec<f32> = (0..n)
            .map(|k| if keep[k] { flood.filled[k] } else { ground[k] })
            .collect();
        for &c in flood.order.iter().rev() {
            if let Some(r) = self.neighbour(c, flood.down[c])
                && !keep[r]
            {
                low[r] = low[r].min(low[c]);
            }
        }
        let breached = (0..n)
            .map(|k| {
                if keep[k] {
                    ground[k]
                } else {
                    ground[k].min(low[k])
                }
            })
            .collect();
        (breached, keep)
    }

    /// Rivers cut into `ground` by one implicit stream-power step: a node sinks towards its
    /// (already incised) receiver the more water passes it, at most `max_incision`. Lakes are
    /// left alone. Heights still fall along every flow path. Some streams joining a much bigger
    /// river keep their height: hanging valleys, whose water falls into the main valley.
    fn incise(
        &self,
        ground: &[f32],
        lakes: &[bool],
        flood: &Flood,
        flow: &[f32],
        s: &Settings,
    ) -> Vec<f32> {
        let mut incised = ground.to_vec();
        for &c in &flood.order {
            if lakes[c] {
                continue;
            }
            let Some(r) = self.neighbour(c, flood.down[c]) else {
                continue;
            };
            if flow[c] >= s.source_area_km2
                && flow[r] >= HANGING_FLOW * flow[c]
                && self.chance(c, HANGING_SALT) < s.forms.hanging_valleys
            {
                incised[c] = ground[c].max(incised[r]);
                continue;
            }
            let distance = if flood.down[c].is_multiple_of(2) {
                1.0
            } else {
                std::f32::consts::SQRT_2
            };
            let f = s.erosion * flow[c].max(0.0).sqrt() / distance;
            let lowered = (ground[c] + f * incised[r]) / (1.0 + f);
            incised[c] = lowered.max(ground[c] - s.max_incision).max(incised[r]);
        }
        incised
    }

    /// Lowers the filled height of each river node to the lowest ground along the way to its
    /// receiver: the land between lattice nodes may dip below the line between them, and a
    /// river's water stays below the land along its whole reach.
    fn lower_to_reaches(
        &self,
        land: &dyn Land,
        ground: &[f32],
        flood: &mut Flood,
        flow: &[f32],
        s: &Settings,
    ) {
        for &c in &flood.order {
            if flow[c] < s.source_area_km2 || flood.filled[c] > ground[c] {
                continue;
            }
            let Some(r) = self.neighbour(c, flood.down[c]) else {
                continue;
            };
            let ([ax, az], [bx, bz]) = (self.position(c), self.position(r));
            for t in REACH_SAMPLES {
                let (_, ground) = land.column(ax + (bx - ax) * t, az + (bz - az) * t);
                flood.filled[c] = flood.filled[c].min(ground);
            }
        }
    }

    /// Nodes from the second flood: lakes, rivers with their levels, widths and orders.
    fn assemble(
        &mut self,
        land: &dyn Land,
        ground: &[f32],
        flood: &Flood,
        (flow, ups): (&[f32], &[u8]),
        s: &Settings,
    ) {
        self.classify(ground, flood, flow, s);
        for (node, &up) in self.nodes.iter_mut().zip(ups) {
            node.up = up;
        }
        self.lower_lakes(land);
        self.set_levels(flood, flow, s);
        self.set_orders(flood);
        self.lakes = self.find_lakes().into_boxed_slice();
    }

    /// Each node's kind and its own level: a lake's surface, a river's water below its land.
    fn classify(&mut self, ground: &[f32], flood: &Flood, flow: &[f32], s: &Settings) {
        let mut nodes = vec![Node::default(); self.len()];
        for &c in &flood.order {
            let lake = flood.filled[c] - ground[c] >= s.min_lake_depth.max(0.01);
            let node = &mut nodes[c];
            node.down = flood.down[c];
            node.kind = if lake {
                node.level = flood.filled[c];
                Kind::Lake
            } else if flow[c] >= s.source_area_km2 {
                node.level = flood.filled[c] - FREEBOARD_BLOCKS;
                Kind::River
            } else {
                Kind::Land
            };
        }
        self.nodes = nodes.into_boxed_slice();
        // A lake's outflow begins in the lake: its node by the outlet carries the river. Upstream
        // nodes first, so the river does not reach back from that node through the lake.
        for &c in flood.order.iter().rev() {
            let outlet = self
                .neighbour(c, flood.down[c])
                .is_some_and(|r| self.nodes[r].kind != Kind::Lake);
            if self.nodes[c].kind == Kind::Lake && outlet && flow[c] >= s.source_area_km2 {
                self.nodes[c].kind = Kind::River;
            }
        }
    }

    /// Lowers each lake below the land around it: the lattice sees its rim only at the nodes,
    /// so the ground is sampled where the shore lies, between the lake's nodes and their dry
    /// neighbours.
    fn lower_lakes(&mut self, land: &dyn Land) {
        let mut seen = vec![false; self.len()];
        let (mut stack, mut members) = (Vec::new(), Vec::new());
        for start in 0..self.len() {
            if seen[start] || self.nodes[start].kind != Kind::Lake {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            members.clear();
            let mut level = f32::NEG_INFINITY;
            let mut rim = f32::INFINITY;
            while let Some(c) = stack.pop() {
                members.push(c);
                level = level.max(self.nodes[c].level);
                let [ax, az] = self.position(c);
                for dir in 0..8 {
                    let Some(nb) = self.neighbour(c, dir) else {
                        continue;
                    };
                    if self.nodes[nb].kind == Kind::Lake {
                        if !seen[nb] {
                            seen[nb] = true;
                            stack.push(nb);
                        }
                        continue;
                    }
                    let [bx, bz] = self.position(nb);
                    for t in SHORE_SAMPLES {
                        let (_, ground) = land.column(ax + (bx - ax) * t, az + (bz - az) * t);
                        rim = rim.min(ground);
                    }
                }
            }
            let level = level.min(rim + LAKE_DAM_BLOCKS - FREEBOARD_BLOCKS);
            for &c in &members {
                self.nodes[c].level = level;
            }
        }
    }

    /// River levels: never above any level upstream nor below the sea, so water never rises
    /// on its way, and lakes no higher than the rivers flowing into them; waterfalls where they
    /// drop much; widths and depths from the flow.
    fn set_levels(&mut self, flood: &Flood, flow: &[f32], s: &Settings) {
        loop {
            let mut cap = vec![f32::INFINITY; self.len()];
            for &c in flood.order.iter().rev() {
                let node = &mut self.nodes[c];
                match node.kind {
                    Kind::River => node.level = node.level.min(cap[c]).max(s.sea_level),
                    Kind::Lake => node.level = node.level.min(cap[c]),
                    Kind::Land | Kind::Sea => continue,
                }
                let level = node.level;
                if let Some(r) = self.neighbour(c, flood.down[c]) {
                    cap[r] = cap[r].min(level);
                }
            }
            // A lake lowered at one node stands that low everywhere; the water below it follows.
            if !self.level_lakes() {
                break;
            }
        }
        for &c in &flood.order {
            if self.nodes[c].kind != Kind::River {
                continue;
            }
            let below = self.receiver(c).map_or(s.sea_level, |(_, level)| level);
            let node = &mut self.nodes[c];
            // Placed along the reach once the courses are known (`Plan::place_falls`).
            node.fall = u8::from(node.level - below > s.waterfall_drop);
            let size = size(flow[c], s);
            node.width = quantize(lerp(s.width, size) * 4.0);
            node.depth = quantize(lerp(s.depth, size) * 8.0);
        }
    }

    /// Gives every node of each lake the lowest level of its nodes; whether any changed.
    fn level_lakes(&mut self) -> bool {
        let mut seen = vec![false; self.len()];
        let (mut stack, mut members) = (Vec::new(), Vec::new());
        let mut changed = false;
        for start in 0..self.len() {
            if seen[start] || self.nodes[start].kind != Kind::Lake {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            members.clear();
            let mut level = f32::INFINITY;
            while let Some(c) = stack.pop() {
                members.push(c);
                level = level.min(self.nodes[c].level);
                for dir in 0..8 {
                    if let Some(nb) = self.neighbour(c, dir)
                        && !seen[nb]
                        && self.nodes[nb].kind == Kind::Lake
                    {
                        seen[nb] = true;
                        stack.push(nb);
                    }
                }
            }
            for &c in &members {
                changed |= self.nodes[c].level > level;
                self.nodes[c].level = level;
            }
        }
        changed
    }

    /// Strahler orders, upstream first, passed on through lakes.
    fn set_orders(&mut self, flood: &Flood) {
        let mut count = vec![(0_u8, 0_u8); self.len()];
        for &c in flood.order.iter().rev() {
            if !matches!(self.nodes[c].kind, Kind::River | Kind::Lake) {
                continue;
            }
            let (top, times) = count[c];
            let order = match (top, times) {
                (0, _) => 1,
                (t, n) if n >= 2 => t.saturating_add(1),
                (t, _) => t,
            };
            self.nodes[c].order = order;
            if let Some(r) = self.neighbour(c, self.nodes[c].down) {
                let up = &mut count[r];
                if order > up.0 {
                    *up = (order, 1);
                } else if order == up.0 {
                    up.1 = up.1.saturating_add(1);
                }
            }
        }
    }

    /// The lakes: connected lake nodes, in the order of their first node.
    fn find_lakes(&self) -> Vec<Lake> {
        let mut seen = vec![false; self.len()];
        let mut lakes = Vec::new();
        let mut stack = Vec::new();
        let half = self.spacing * (0.5 + JITTER);
        let node_area = crate::to_f32(self.spacing * self.spacing);
        for start in 0..self.len() {
            if seen[start] || self.nodes[start].kind != Kind::Lake {
                continue;
            }
            let [x, z] = self.position(start);
            let mut lake = Lake {
                bounds: Bounds {
                    x0: x - half,
                    z0: z - half,
                    x1: x + half,
                    z1: z + half,
                },
                level: self.nodes[start].level,
                area_blocks: 0.0,
            };
            seen[start] = true;
            stack.push(start);
            while let Some(c) = stack.pop() {
                let [x, z] = self.position(c);
                let b = &mut lake.bounds;
                (b.x0, b.z0) = (b.x0.min(x - half), b.z0.min(z - half));
                (b.x1, b.z1) = (b.x1.max(x + half), b.z1.max(z + half));
                lake.level = lake.level.max(self.nodes[c].level);
                lake.area_blocks += node_area;
                for dir in 0..8 {
                    if let Some(nb) = self.neighbour(c, dir)
                        && !seen[nb]
                        && self.nodes[nb].kind == Kind::Lake
                    {
                        seen[nb] = true;
                        stack.push(nb);
                    }
                }
            }
            lakes.push(lake);
        }
        lakes
    }
}

/// The lattice's input from the land.
struct Terrain {
    ground: Vec<f32>,
    /// Whether a node is this cell's land above the sea.
    land: Vec<bool>,
    /// Rain per node, km² of average catchment.
    rain: Vec<f32>,
}

/// The result of a priority flood.
struct Flood {
    /// Ground with depressions filled up to their outlets.
    filled: Vec<f32>,
    /// Direction of each land node's receiver.
    down: Vec<u8>,
    /// The land nodes, each after its receiver.
    order: Vec<usize>,
}

/// Water passing each node, in km² of average catchment: its rain and everything upstream.
fn accumulate(plan: &Plan, flood: &Flood, rain: &[f32]) -> Vec<f32> {
    let mut flow = rain.to_vec();
    for &c in flood.order.iter().rev() {
        if let Some(r) = plan.neighbour(c, flood.down[c]) {
            let here = flow[c];
            flow[r] += here;
        }
    }
    flow
}

/// How big a river is from its flow, `0..=1`: 0 where streams begin, 1 at a big river's
/// catchment; widths and depths grow with the square root of the flow, as in nature.
fn size(flow: f32, s: &Settings) -> f32 {
    let (low, high) = (s.source_area_km2.sqrt(), s.big_river_area_km2.sqrt());
    ((flow.max(0.0).sqrt() - low) / (high - low).max(1e-3)).clamp(0.0, 1.0)
}

fn lerp([a, b]: [f32; 2], t: f32) -> f32 {
    a + (b - a) * t
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u8 first"
)]
fn quantize(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "lattice indices of blocks within the world stay far inside i32"
)]
fn to_i32(v: f64) -> i32 {
    v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

fn to_i32_usize(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// A key ordering heights as `f32::total_cmp` does.
fn order_key(v: f32) -> u32 {
    let bits = v.to_bits();
    if bits >> 31 == 1 {
        !bits
    } else {
        bits | 1 << 31
    }
}
