//! The parts trees are built of, shared by every species: trunks, branches, leaf clusters,
//! vines, nests, leaf litter, ground cover and fallen trunks. Everything random comes from the
//! tree's [`Rng`], drawn the same way whatever the canvas holds, and decorations are placed by
//! the tree's own geometry ([`Crown`]) rather than by looking at blocks other trees may have
//! placed: a tree grows the same whichever of its neighbours grew first.
//!
//! Leaves carry their distance to the nearest log so they decay naturally once the tree is cut:
//! a cluster around a branch tip (a log) gives each leaf its Manhattan distance to that tip,
//! which is never below the true distance; leaves farther than 6 are not placed.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Layer, Spot, Tree};
use soulgen_noise::Lobes;
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use super::blocks::{Decor, Wood};

/// Horizontal steps to the north, east, south and west (the order of `blocks::SIDES`).
pub(crate) const DIRS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

/// Log axes (index into [`Wood::log`]).
pub(crate) const X: usize = 0;
pub(crate) const Y: usize = 1;
pub(crate) const Z: usize = 2;

/// The side opposite `side`.
pub(crate) const fn opposite(side: usize) -> usize {
    (side + 2) % 4
}

/// The random numbers of one tree.
#[derive(Debug, Clone)]
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix64(self.0)
    }

    /// A value in `[0, 1)`.
    pub(crate) fn unit(&mut self) -> f64 {
        hash::unit(self.next())
    }

    /// A value in `[lo, hi)`.
    pub(crate) fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    /// An integer in `lo..=hi`.
    pub(crate) fn int(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        lo + round(self.unit() * f64::from(hi - lo + 1) - 0.5).clamp(0, hi - lo)
    }

    /// An index below `n` (`n > 0`).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.int(0, i32::try_from(n).unwrap_or(1) - 1)).unwrap_or(0)
    }

    /// True with probability `p`.
    pub(crate) fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

/// `v` rounded to the nearest block (saturating).
#[expect(
    clippy::cast_possible_truncation,
    reason = "tree coordinates stay far inside i32; `as` saturates"
)]
pub(crate) fn round(v: f64) -> i32 {
    v.round() as i32
}

/// A block coordinate as `f64`.
pub(crate) fn f(v: i32) -> f64 {
    f64::from(v)
}

/// The height of `tree` in `min..=max` blocks by its size.
pub(crate) fn height(tree: &Tree, min: i32, max: i32) -> i32 {
    min + round(f(max - min) * f64::from(tree.size))
}

/// A hash of a block position, for decisions that must not depend on the order of placing.
fn at3(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    mix64(seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z))
}

/// The leaf clusters of a tree, recorded as they are placed, for decorations that hang from
/// them or sit beside them. Points are found by the clusters' own shapes, so a decoration
/// always touches a leaf of its cluster, whatever other trees placed.
#[derive(Debug, Clone)]
pub(crate) struct Crown<const N: usize = 32> {
    clusters: [Cluster; N],
    len: usize,
}

impl Crown {
    /// An empty crown of up to 32 clusters, as one ordinary tree has.
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

impl<const N: usize> Default for Crown<N> {
    fn default() -> Self {
        Self {
            clusters: [Cluster::default(); N],
            len: 0,
        }
    }
}

/// One recorded leaf cluster: its centre, radii and seed.
#[derive(Debug, Clone, Copy, Default)]
struct Cluster {
    centre: [i32; 3],
    rh: f64,
    rv: f64,
    seed: u64,
}

impl Cluster {
    /// Whether the cluster holds a leaf (or its centre log) at `centre + d`.
    fn holds(&self, [dx, dy, dz]: [i32; 3]) -> bool {
        let distance = dx.abs() + dy.abs() + dz.abs();
        if distance == 0 {
            return true;
        }
        let [x, y, z] = self.centre;
        distance <= 6
            && holds(
                (self.rh, self.rv, ROUGH),
                [dx, dy, dz],
                at3(self.seed, x + dx, y + dy, z + dz),
            )
    }
}

/// Whether a cluster of radii `rh`, `rv` and roughness `rough` holds a leaf at offset `d`
/// from its centre, with the position's draw `draw`.
fn holds((rh, rv, rough): (f64, f64, f64), [dx, dy, dz]: [i32; 3], draw: u64) -> bool {
    let (nx, ny, nz) = (f(dx) / rh, f(dy) / rv, f(dz) / rh);
    let jitter = (hash::unit(draw) - 0.5) * 2.0 * rough;
    nx * nx + ny * ny + nz * nz <= 1.0 + jitter
}

/// The roughness of crown clusters.
const ROUGH: f64 = 0.35;

impl<const N: usize> Crown<N> {
    /// Places a [`Wood::cluster`] and records it.
    pub(crate) fn cluster(
        &mut self,
        wood: &Wood,
        c: &mut Canvas<'_, '_>,
        centre: [i32; 3],
        radii: (f64, f64),
        seed: u64,
    ) {
        self.mixed(wood, c, centre, radii, (seed, wood, 0.0));
    }

    /// Places a [`Wood::mixed_cluster`] and records it; a cluster wholly outside the canvas's
    /// clip is only recorded.
    pub(crate) fn mixed(
        &mut self,
        wood: &Wood,
        c: &mut Canvas<'_, '_>,
        centre: [i32; 3],
        (rh, rv): (f64, f64),
        (seed, other, share): (u64, &Wood, f64),
    ) {
        let [x0, z0, x1, z1] = c.clip();
        let h = round(rh + 0.5);
        if centre[0] + h >= x0 && centre[0] - h <= x1 && centre[2] + h >= z0 && centre[2] - h <= z1
        {
            wood.mixed_cluster(c, centre, (rh, rv), ROUGH, (seed, other, share));
        }
        if let Some(slot) = self.clusters.get_mut(self.len) {
            *slot = Cluster {
                centre,
                rh,
                rv,
                seed,
            };
            self.len += 1;
        }
    }

    fn pick(&self, rng: &mut Rng) -> Option<Cluster> {
        let i = rng.below(self.len.max(1));
        self.clusters[..self.len].get(i).copied()
    }

    /// A point just outside the side of a random cluster, beside its outermost leaf at a random
    /// height, with the side it lies on (the cluster is on the opposite side).
    pub(crate) fn beside(&self, rng: &mut Rng) -> Option<([i32; 3], usize)> {
        let side = rng.below(4);
        let up = rng.range(-0.5, 0.5);
        let cluster = self.pick(rng)?;
        let dy = round(up * cluster.rv);
        let [dx, dz] = DIRS[side];
        let out = (0..=round(cluster.rh + 0.5))
            .rev()
            .find(|&o| cluster.holds([dx * o, dy, dz * o]))?
            + 1;
        let [x, y, z] = cluster.centre;
        Some(([x + dx * out, y + dy, z + dz * out], side))
    }

    /// A point just below the lowest leaf of a random cluster at a random place of its
    /// underside, with that cluster's centre.
    pub(crate) fn below(&self, rng: &mut Rng) -> Option<([i32; 3], [i32; 3])> {
        let (ox, oz) = (rng.range(-0.8, 0.8), rng.range(-0.8, 0.8));
        let cluster = self.pick(rng)?;
        let (dx, dz) = (round(ox * cluster.rh), round(oz * cluster.rh));
        let v = round(cluster.rv + 0.5);
        let dy = (-v..=v).find(|&dy| cluster.holds([dx, dy, dz]))?;
        let [x, y, z] = cluster.centre;
        Some(([x + dx, y + dy - 1, z + dz], cluster.centre))
    }
}

impl Wood {
    /// A log along `axis` at `p`.
    pub(crate) fn log(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], axis: usize) -> bool {
        c.place(x, y, z, self.log[axis], Layer::Log)
    }

    /// A leaf at `p`, `distance` from the nearest log (1..=6).
    pub(crate) fn leaf(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], distance: i32) {
        let Ok(d) = u8::try_from(distance.clamp(1, 6)) else {
            return;
        };
        c.place(x, y, z, self.leaves[usize::from(d - 1)], Layer::Leaves(d));
    }

    /// A trunk `width` columns wide (1, 2 or 3) from `y` up `height` blocks, its columns reaching
    /// down to the ground where it falls away (up to 4 blocks), with dirt under it.
    pub(crate) fn trunk(
        &self,
        c: &mut Canvas<'_, '_>,
        [x, y, z]: [i32; 3],
        height: i32,
        width: i32,
        dirt: BlockId,
    ) {
        for dx in 0..width {
            for dz in 0..width {
                let (cx, cz) = (x + dx, z + dz);
                let ground = c.ground(cx, cz, y - 1, y - 5);
                let bottom = ground.map_or(y, |(g, _)| g + 1);
                for ty in bottom..y + height {
                    self.log(c, [cx, ty, cz], Y);
                }
                if let Some((g, Spot::Soil)) = ground {
                    c.place(cx, g, cz, dirt, Layer::Ground);
                }
            }
        }
    }

    /// A branch of logs from `from` to `to`, along the axis it runs most; returns its end.
    pub(crate) fn branch(&self, c: &mut Canvas<'_, '_>, from: [f64; 3], to: [f64; 3]) -> [i32; 3] {
        let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let (ax, ay, az) = (d[0].abs(), d[1].abs(), d[2].abs());
        let axis = if ay >= ax && ay >= az {
            Y
        } else if ax >= az {
            X
        } else {
            Z
        };
        let steps = round(ax.max(ay).max(az)).max(1);
        let mut end = [round(from[0]), round(from[1]), round(from[2])];
        for i in 0..=steps {
            let t = f(i) / f(steps);
            end = [
                round(from[0] + d[0] * t),
                round(from[1] + d[1] * t),
                round(from[2] + d[2] * t),
            ];
            self.log(c, end, axis);
        }
        end
    }

    /// An ellipsoid of leaves around `centre` (a log) with horizontal radius `rh` and vertical
    /// `rv` (each at most about 4 so every leaf stays within 6 of the centre), its surface
    /// broken by `rough` (0 smooth, 0.5 ragged).
    pub(crate) fn cluster(
        &self,
        c: &mut Canvas<'_, '_>,
        centre: [i32; 3],
        radii: (f64, f64),
        rough: f64,
        seed: u64,
    ) {
        self.mixed_cluster(c, centre, radii, rough, (seed, self, 0.0));
    }

    /// [`Self::cluster`] with a share `share` of its leaves from `other` (flowering azalea).
    pub(crate) fn mixed_cluster(
        &self,
        c: &mut Canvas<'_, '_>,
        centre: [i32; 3],
        (rh, rv): (f64, f64),
        rough: f64,
        (seed, other, share): (u64, &Self, f64),
    ) {
        let (h, v) = (round(rh + 0.5), round(rv + 0.5));
        for dy in -v..=v {
            for dz in -h..=h {
                for dx in -h..=h {
                    let distance = dx.abs() + dy.abs() + dz.abs();
                    if distance == 0 || distance > 6 {
                        continue;
                    }
                    let p = [centre[0] + dx, centre[1] + dy, centre[2] + dz];
                    let draw = at3(seed, p[0], p[1], p[2]);
                    if !holds((rh, rv, rough), [dx, dy, dz], draw) {
                        continue;
                    }
                    let wood = if hash::unit(mix64(draw)) < share {
                        other
                    } else {
                        self
                    };
                    wood.leaf(c, p, distance);
                }
            }
        }
    }
}

/// `count` vines hanging from the sides of the crown's clusters, each up to `max_len` long.
pub(crate) fn vines<const N: usize>(
    c: &mut Canvas<'_, '_>,
    decor: &Decor,
    crown: &Crown<N>,
    rng: &mut Rng,
    (count, max_len): (u32, i32),
) {
    for _ in 0..count {
        let len = rng.int(1, max_len);
        if let Some((top, side)) = crown.beside(rng) {
            hang(c, decor.vine[opposite(side)], top, len);
        }
    }
}

/// `block` hanging down from `top` up to `len` blocks, through open space (other trees'
/// blocks stay, the strand goes on below them), stopping at the ground or water.
pub(crate) fn hang(c: &mut Canvas<'_, '_>, block: BlockId, [x, y, z]: [i32; 3], len: i32) {
    for i in 0..len {
        if !c.spot(x, y - i, z).is_open() {
            break;
        }
        c.place(x, y - i, z, block, Layer::Decor);
    }
}

/// Vines climbing the sides of a trunk at `(x, z)`, `width` columns wide, from `y0` to `y1`,
/// each block with probability `chance`.
pub(crate) fn trunk_vines(
    c: &mut Canvas<'_, '_>,
    decor: &Decor,
    [x, z, width]: [i32; 3],
    (y0, y1): (i32, i32),
    rng: &mut Rng,
    chance: f64,
) {
    for y in y0..y1 {
        for i in 0..width {
            let faces = [
                (x + i, z - 1, 0),
                (x + width, z + i, 1),
                (x + i, z + width, 2),
                (x - 1, z + i, 3),
            ];
            for (vx, vz, side) in faces {
                if rng.chance(chance) {
                    c.place(vx, y, vz, decor.vine[opposite(side)], Layer::Decor);
                }
            }
        }
    }
}

/// A bee nest on a random side of the trunk at `(x, y, z)`, opening away from it.
pub(crate) fn bee_nest(c: &mut Canvas<'_, '_>, decor: &Decor, [x, y, z]: [i32; 3], rng: &mut Rng) {
    let side = rng.below(4);
    let [dx, dz] = DIRS[side];
    c.place(x + dx, y, z + dz, decor.bee_nest[side], Layer::Decor);
}

/// The ground surface near `(x, z)`: the highest ground within 4 blocks of `y`, looking
/// through air, plants and trees; `None` if it lies buried (inside a cliff rising above the
/// window), so that what covers buried blocks never matters.
pub(crate) fn surface(c: &Canvas<'_, '_>, x: i32, z: i32, y: i32) -> Option<(i32, Spot)> {
    c.ground(x, z, y + 4, y - 5)
        .filter(|&(g, _)| c.spot(x, g + 1, z).is_open())
}

/// The seed of decorations chosen by position: two trees putting a decoration at the same
/// place choose the same one.
const SPOT_SEED: u64 = 0x1eaf_5eed;

/// `count` blocks of `pick` on the ground around `(x, z)` within `radius`, near height `y`,
/// on soil only.
pub(crate) fn scatter(
    c: &mut Canvas<'_, '_>,
    [x, y, z]: [i32; 3],
    radius: f64,
    count: u32,
    rng: &mut Rng,
    pick: &dyn Fn(u64) -> BlockId,
) {
    for _ in 0..count {
        let (ox, oz) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        if ox * ox + oz * oz > 1.0 {
            continue;
        }
        let (px, pz) = (x + round(ox * radius), z + round(oz * radius));
        if let Some((top, Spot::Soil)) = surface(c, px, pz, y) {
            let block = pick(at3(SPOT_SEED, px, top + 1, pz));
            c.place(px, top + 1, pz, block, Layer::Decor);
        }
    }
}

/// Leaf litter around a trunk.
pub(crate) fn litter(
    c: &mut Canvas<'_, '_>,
    decor: &Decor,
    at: [i32; 3],
    radius: f64,
    count: u32,
    rng: &mut Rng,
) {
    scatter(c, at, radius, count, rng, &|h| {
        decor.leaf_litter[usize::try_from(h % 16).unwrap_or(0)]
    });
}

/// How far a patch of ground cover swings in and out, a share of its radius.
pub(crate) const PATCH_SWING: f64 = 0.3;

/// Replaces the top soil around `(x, z)` within about `radius` (in random lobes) with `block`
/// (podzol, rooted dirt, moss), each column with probability `chance`, thinning towards the
/// edge.
pub(crate) fn ground_cover(
    c: &mut Canvas<'_, '_>,
    block: BlockId,
    [x, y, z]: [i32; 3],
    radius: f64,
    chance: f64,
    rng: &mut Rng,
) {
    let r = round(radius * (1.0 + PATCH_SWING));
    let lobes = Lobes::new(hash::at2(0x9c0e, x, z), 2, 4);
    for dz in -r..=r {
        for dx in -r..=r {
            let (fx, fz) = (f(dx), f(dz));
            let edge = fx.hypot(fz) / (radius * (1.0 + PATCH_SWING * lobes.towards(fx, fz)));
            if edge > 1.0 || !rng.chance(chance * (1.2 - edge).min(1.0)) {
                continue;
            }
            if let Some((top, Spot::Soil)) = surface(c, x + dx, z + dz, y) {
                c.place(x + dx, top, z + dz, block, Layer::Ground);
            }
        }
    }
}

/// What grows on a fallen trunk.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Moulder {
    /// Share of the trunk's top blocks with a red or brown mushroom.
    pub(crate) mushrooms: f64,
    /// Share of the trunk's side blocks with a shelf mushroom.
    pub(crate) shelves: f64,
    /// Vines on the stump.
    pub(crate) vines: bool,
}

/// A fallen tree: a stump at the tree's position and its trunk of `length` blocks lying on the
/// ground beside it, along X or Z, as far as the ground carries it.
pub(crate) fn fallen(
    c: &mut Canvas<'_, '_>,
    (wood, decor): (&Wood, &Decor),
    tree: &Tree,
    length: i32,
    moulder: Moulder,
    rng: &mut Rng,
) {
    let (x, y, z) = (tree.x, tree.y, tree.z);
    wood.log(c, [x, y, z], Y);
    if moulder.vines {
        trunk_vines(c, decor, [x, z, 1], (y, y + 1), rng, 0.5);
    }
    let side = rng.below(4);
    let [dx, dz] = DIRS[side];
    let axis = if dx == 0 { Z } else { X };
    let gap = rng.int(1, 2);
    for i in gap + 1..=gap + length {
        let (px, pz) = (x + dx * i, z + dz * i);
        let mushroom = rng.chance(moulder.mushrooms);
        let shelf = rng.chance(moulder.shelves);
        let face = (side + if rng.chance(0.5) { 1 } else { 3 }) % 4;
        if !c.spot(px, y, pz).is_open()
            || !c.spot(px, y - 1, pz).is_ground()
            || c.cleared(px, pz, 2)
            || c.on_lane(px, pz, 1.0)
        {
            break;
        }
        wood.log(c, [px, y, pz], axis);
        if mushroom {
            let pick = at3(SPOT_SEED, px, y + 1, pz) % 2;
            let block = decor.mushrooms[usize::try_from(pick).unwrap_or(0)];
            c.place(px, y + 1, pz, block, Layer::Decor);
        }
        if shelf {
            let [fx, fz] = DIRS[face];
            c.place(
                px + fx,
                y,
                pz + fz,
                decor.shelf_mushroom[face],
                Layer::Decor,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_stays_in_its_ranges() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            let i = rng.int(-2, 3);
            assert!((-2..=3).contains(&i));
            assert!(rng.below(4) < 4);
            let v = rng.range(1.0, 2.0);
            assert!((1.0..2.0).contains(&v));
        }
        assert_eq!(Rng::new(9).next(), Rng::new(9).next());
    }
}
