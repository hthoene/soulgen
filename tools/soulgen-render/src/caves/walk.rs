//! What a caver meets: sights found in the grid (rooms, lakes, shafts, dressed pockets), random
//! walks along cave floors that count them per 100 blocks of passage, and the walkable routes
//! from the surface to every sight and every cave floor.

use rustc_hash::{FxHashMap, FxHashSet};

use super::grid::{
    AIR, CLASS, CUBE, DRESSING, Grid, MARK_B, OPEN, OPEN_SHIFT, SKY, SOLID, Tally, WATER,
};
use super::measure::{DROP, fall_beside};

/// The tiers of `docs/design/caves.md` section 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Tier {
    Small,
    Notable,
    Highlight,
    Legendary,
}

impl Tier {
    pub(crate) const ALL: [Tier; 4] =
        [Tier::Small, Tier::Notable, Tier::Highlight, Tier::Legendary];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Tier::Small => "small sight",
            Tier::Notable => "notable",
            Tier::Highlight => "highlight",
            Tier::Legendary => "legendary",
        }
    }

    pub(crate) fn plural(self) -> &'static str {
        match self {
            Tier::Small => "small sights",
            Tier::Notable => "notables",
            Tier::Highlight => "highlights",
            Tier::Legendary => "legendary sights",
        }
    }

    /// The plan's target rhythm.
    pub(crate) fn target(self) -> &'static str {
        match self {
            Tier::Small => "every 30–60 blocks of passage",
            Tier::Notable => "every 150–250 blocks of passage",
            Tier::Highlight => "2–4 per km²",
            Tier::Legendary => "1 per 36 km²",
        }
    }
}

/// Something a caver may meet, with the 8-block cubes it fills.
#[derive(Debug, Clone)]
pub(crate) struct Feature {
    pub(crate) tier: Tier,
    pub(crate) kind: &'static str,
    pub(crate) size: u64,
    pub(crate) at: [i32; 3],
    pub(crate) cubes: Vec<u32>,
}

/// Cube coordinates of a cube key.
fn cube_xyz(g: &Grid, key: u32) -> (usize, usize, usize) {
    let (cw, cd) = (g.w.div_ceil(CUBE), g.d.div_ceil(CUBE));
    let k = key as usize;
    (k % cw, k / (cw * cd), (k / cw) % cd)
}

fn cube_key_of(g: &Grid, (x, y, z): (usize, usize, usize)) -> Option<u32> {
    let (cw, cd, ch) = (g.w.div_ceil(CUBE), g.d.div_ceil(CUBE), g.h.div_ceil(CUBE));
    (x < cw && z < cd && y < ch)
        .then(|| u32::try_from((y * cd + z) * cw + x).ok())
        .flatten()
}

/// Groups of 26-connected cubes.
fn clusters(g: &Grid, cubes: &FxHashSet<u32>) -> Vec<Vec<u32>> {
    let mut seen: FxHashSet<u32> = FxHashSet::default();
    let mut out = Vec::new();
    for &start in cubes {
        if !seen.insert(start) {
            continue;
        }
        let mut group = vec![start];
        let mut i = 0;
        while let Some(&k) = group.get(i) {
            i += 1;
            let (x, y, z) = cube_xyz(g, k);
            for (dx, dy, dz) in around(1, 1) {
                let n = (
                    x.wrapping_add_signed(dx),
                    y.wrapping_add_signed(dy),
                    z.wrapping_add_signed(dz),
                );
                if let Some(n) = cube_key_of(g, n)
                    && cubes.contains(&n)
                    && seen.insert(n)
                {
                    group.push(n);
                }
            }
        }
        out.push(group);
    }
    out
}

/// Offsets within `r` horizontally and `ry` vertically.
fn around(r: isize, ry: isize) -> impl Iterator<Item = (isize, isize, isize)> {
    (-ry..=ry).flat_map(move |dy| (-r..=r).flat_map(move |dz| (-r..=r).map(move |dx| (dx, dy, dz))))
}

/// A feature of a cluster of cubes.
fn feature(g: &Grid, cubes: Vec<u32>, tier: Tier, kind: &'static str, size: u64) -> Feature {
    let (x, y, z) = cube_xyz(g, cubes[0]);
    let at = [
        g.x0 + super::grid::to_i32(x * CUBE),
        g.ymin + super::grid::to_i32(y * CUBE),
        g.z0 + super::grid::to_i32(z * CUBE),
    ];
    Feature {
        tier,
        kind,
        size,
        at,
        cubes,
    }
}

/// Shafts, chasms and abysses from the vertical runs of 20+ blocks `(x, z, first layer, len)`
/// that are narrow across (not the inside of a hall): runs open less than 12 blocks across in
/// their middle make a shaft if 30+ deep; a rift of 300+ columns with runs of 40+ blocks, 64+ blocks
/// long, is a chasm; a run of 150+ blocks an abyss.
pub(crate) fn shafts(g: &Grid, tall: &[(usize, usize, usize, usize)]) -> Vec<Feature> {
    // Per cube: the longest run, the narrowest across, columns with a run of 40+ starting here.
    let mut cubes: FxHashMap<u32, (usize, u8, u64)> = FxHashMap::default();
    for &(x, z, first, len) in tall {
        let middle = g.cells[g.idx(x, first + len / 2, z)];
        let across = (middle & OPEN) >> OPEN_SHIFT;
        if across >= 5 {
            continue;
        }
        for y in (first..first + len).step_by(CUBE) {
            if let Some(k) = cube_key_of(g, (x / CUBE, y / CUBE, z / CUBE)) {
                let e = cubes.entry(k).or_insert((0, across, 0));
                *e = (e.0.max(len), e.1.min(across), e.2);
                if y == first && len >= 40 {
                    e.2 += 1;
                }
            }
        }
    }
    let keys: FxHashSet<u32> = cubes.keys().copied().collect();
    clusters(g, &keys)
        .into_iter()
        .filter_map(|group| {
            let run = group.iter().map(|k| cubes[k].0).max().unwrap_or(0);
            let narrow = group.iter().all(|k| cubes[k].1 <= 3);
            let deep: u64 = group.iter().map(|k| cubes[k].2).sum();
            let (mut lo, mut hi) = ((usize::MAX, usize::MAX), (0, 0));
            for &k in &group {
                let (x, _, z) = cube_xyz(g, k);
                lo = (lo.0.min(x), lo.1.min(z));
                hi = (hi.0.max(x), hi.1.max(z));
            }
            let extent = (hi.0 - lo.0).max(hi.1 - lo.1) * CUBE + CUBE;
            let (tier, kind) = match (run, extent, deep) {
                (150.., _, _) => (Tier::Legendary, "abyss"),
                (40.., 64.., 300..) => (Tier::Highlight, "chasm"),
                (30.., _, _) if narrow => (Tier::Notable, "shaft"),
                _ => return None,
            };
            Some(feature(g, group, tier, kind, run as u64))
        })
        .collect()
}

/// Dressed pockets: clusters of cubes with 8+ dressing blocks of a group; crystals and big
/// clusters are notable.
pub(crate) fn dressing(g: &Grid, tally: &Tally) -> Vec<Feature> {
    const KINDS: [(&str, &str); DRESSING.len()] = [
        ("moss pocket", "lush grotto"),
        ("lichen speckles", "glow grotto"),
        ("dripstone pocket", "dripstone grotto"),
        ("clay bed", "clay grotto"),
        ("sculk patch", "sculk expanse"),
        ("crystal pocket", "crystal pocket"),
    ];
    let mut out = Vec::new();
    for (group, (small, big)) in KINDS.iter().enumerate() {
        let cubes: FxHashSet<u32> = tally
            .dressing
            .iter()
            .filter(|(_, n)| n[group] >= 8)
            .map(|(k, _)| *k)
            .collect();
        for cluster in clusters(g, &cubes) {
            let size: u64 = cluster
                .iter()
                .map(|k| u64::from(tally.dressing[k][group]))
                .sum();
            let (tier, kind) = if group == 5 || cluster.len() >= 32 {
                (Tier::Notable, *big)
            } else {
                (Tier::Small, *small)
            };
            out.push(feature(g, cluster, tier, kind, size));
        }
    }
    out
}

/// Features by the cubes they fill.
pub(crate) fn index(features: &[Feature]) -> FxHashMap<u32, Vec<u32>> {
    let mut index: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
    for (id, f) in features.iter().enumerate() {
        for &k in &f.cubes {
            index
                .entry(k)
                .or_default()
                .push(u32::try_from(id).unwrap_or(u32::MAX));
        }
    }
    index
}

/// Passable for a caver: air or water.
fn passable(g: &Grid, i: usize) -> bool {
    matches!(g.class(i), AIR | WATER)
}

/// A place to stand or swim: passable with room for the head, on rock or water or in water.
fn node(g: &Grid, i: usize) -> bool {
    let layer = g.w * g.d;
    if !passable(g, i) || i + layer >= g.cells.len() || !passable(g, i + layer) {
        return false;
    }
    g.class(i) == WATER || (i >= layer && matches!(g.class(i - layer), SOLID | WATER))
}

/// The node a step from `i` in direction `(dx, dz)` leads to: up 1, level or down to `down`.
fn step(g: &Grid, i: usize, (dx, dz): (isize, isize), down: usize) -> Option<usize> {
    let (x, y, z) = g.xyz(i);
    let (nx, nz) = (x.checked_add_signed(dx)?, z.checked_add_signed(dz)?);
    if nx >= g.w || nz >= g.d {
        return None;
    }
    let layer = g.w * g.d;
    let head_up = y + 2 < g.h && passable(g, i + 2 * layer);
    let top = if head_up { y + 1 } else { y };
    (y.saturating_sub(down)..=top.min(g.h - 1))
        .rev()
        .map(|ny| g.idx(nx, ny, nz))
        .find(|&n| node(g, n))
}

const DIRS: [(isize, isize); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// The walk census: per tier and kind the meetings, the passage walked, the drops beside it.
#[derive(Debug, Default)]
pub(crate) struct Walks {
    pub(crate) count: usize,
    /// Blocks of new passage walked.
    pub(crate) passage: f64,
    /// Walks that ended within 50 blocks (closed pockets, dead ends).
    pub(crate) short: usize,
    pub(crate) tiers: FxHashMap<Tier, u64>,
    pub(crate) kinds: FxHashMap<(Tier, &'static str), u64>,
    /// Passage blocks beside an unprotected drop of 20+ blocks.
    pub(crate) drops: u64,
}

/// A small mixing random generator.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    /// Uniform in 0..1.
    #[expect(
        clippy::cast_precision_loss,
        reason = "53 random bits, exact in an f64"
    )]
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    #[expect(clippy::cast_possible_truncation, reason = "the result is below `n`")]
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Blocks of new passage a walk goes at most.
const WALK: f64 = 1500.0;

/// `count` random walks along cave floors, starting in random cave air at least 8 blocks
/// below ground.
pub(crate) fn walk(g: &Grid, features: &[Feature], count: usize, seed: u64) -> Walks {
    let index = index(features);
    let mut rng = Random(seed);
    let mut out = Walks::default();
    let mut tries = 0;
    while out.count < count && tries < count * 100_000 {
        tries += 1;
        let Some(start) = start(g, &mut rng) else {
            continue;
        };
        out.count += 1;
        let passage = walk_one(g, features, &index, start, &mut rng, &mut out);
        out.passage += passage;
        out.short += usize::from(passage < 50.0);
    }
    out
}

/// A floor below a random cell of cave air 8+ blocks deep.
fn start(g: &Grid, rng: &mut Random) -> Option<usize> {
    let mut i = rng.below(g.cells.len());
    let (x, y, z) = g.xyz(i);
    let ground = usize::try_from(g.ground[z * g.w + x]).ok()?;
    if !g.under(i, AIR) || ground < y + 8 {
        return None;
    }
    let layer = g.w * g.d;
    while i >= layer && g.class(i - layer) == AIR {
        i -= layer;
    }
    node(g, i).then_some(i)
}

/// One walk; returns its new passage in blocks.
fn walk_one(
    g: &Grid,
    features: &[Feature],
    index: &FxHashMap<u32, Vec<u32>>,
    start: usize,
    rng: &mut Random,
    out: &mut Walks,
) -> f64 {
    let angle = rng.unit() * std::f64::consts::TAU;
    let mut heading = (angle.cos(), angle.sin());
    let mut visited: FxHashSet<usize> = FxHashSet::default();
    let mut met: FxHashSet<u32> = FxHashSet::default();
    let (mut at, mut passage, mut idle, mut last_drop) = (start, 0.0, 0, f64::MIN);
    for steps in 0.. {
        if passage >= WALK || idle > 200 || steps > 40_000 {
            break;
        }
        let mut best: Option<(f64, usize, (isize, isize))> = None;
        for dir in DIRS {
            let Some(n) = step(g, at, dir, 3) else {
                continue;
            };
            if g.cells[n] & SKY != 0 {
                continue;
            }
            #[expect(clippy::cast_precision_loss, reason = "-1, 0 or 1")]
            let (fx, fz) = (dir.0 as f64, dir.1 as f64);
            let len = fx.hypot(fz);
            let score = (fx * heading.0 + fz * heading.1) / len + 0.6 * rng.unit()
                - if visited.contains(&n) { 1.5 } else { 0.0 };
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, n, dir));
            }
        }
        let Some((_, n, dir)) = best else {
            break;
        };
        #[expect(clippy::cast_precision_loss, reason = "-1, 0 or 1")]
        let (fx, fz) = (dir.0 as f64, dir.1 as f64);
        let len = fx.hypot(fz);
        if visited.contains(&n) {
            idle += 1;
        } else {
            passage += len;
            idle = 0;
            if passage - last_drop >= 16.0 && fall_beside(g, n) >= DROP {
                out.drops += 1;
                last_drop = passage;
            }
        }
        at = n;
        let (x, y, z) = g.xyz(at);
        for (dx, _, dz) in around(2, 0) {
            if let (Some(vx), Some(vz)) = (x.checked_add_signed(dx), z.checked_add_signed(dz))
                && vx < g.w
                && vz < g.d
            {
                visited.insert(g.idx(vx, y, vz));
            }
        }
        heading = (
            0.85 * heading.0 + 0.15 * fx / len,
            0.85 * heading.1 + 0.15 * fz / len,
        );
        if rng.unit() < 0.02 {
            let turn = (rng.unit() - 0.5) * std::f64::consts::PI;
            heading = (
                heading.0 * turn.cos() - heading.1 * turn.sin(),
                heading.0 * turn.sin() + heading.1 * turn.cos(),
            );
        }
        let norm = heading.0.hypot(heading.1).max(1e-9);
        heading = (heading.0 / norm, heading.1 / norm);
        if steps % 2 == 0 {
            sight(g, index, (x, y, z), 2, &mut met);
        }
    }
    for id in met {
        let f = &features[id as usize];
        *out.tiers.entry(f.tier).or_default() += 1;
        *out.kinds.entry((f.tier, f.kind)).or_default() += 1;
    }
    passage
}

/// Notes the features in the cubes within `r` cubes across (one up and down) that a caver
/// standing at `(x, y, z)` sees: a straight line from the eyes into the cube through air or
/// water.
fn sight(
    g: &Grid,
    index: &FxHashMap<u32, Vec<u32>>,
    (x, y, z): (usize, usize, usize),
    r: isize,
    met: &mut FxHashSet<u32>,
) {
    let c = (x / CUBE, y / CUBE, z / CUBE);
    for (dx, dy, dz) in around(r, 1) {
        let n = (
            c.0.wrapping_add_signed(dx),
            c.1.wrapping_add_signed(dy),
            c.2.wrapping_add_signed(dz),
        );
        let Some(ids) = cube_key_of(g, n).and_then(|k| index.get(&k)) else {
            continue;
        };
        if ids.iter().all(|id| met.contains(id)) || !visible(g, (x, y + 1, z), n) {
            continue;
        }
        met.extend(ids);
    }
}

/// Whether the straight line from the centre of block `eye` reaches into cube `cube` through
/// air and water only.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "grid coordinates, far below 2^24"
)]
fn visible(g: &Grid, eye: (usize, usize, usize), cube: (usize, usize, usize)) -> bool {
    let from = [eye.0 as f32 + 0.5, eye.1 as f32 + 0.5, eye.2 as f32 + 0.5];
    let half = CUBE as f32 / 2.0;
    let to = [
        (cube.0 * CUBE) as f32 + half,
        (cube.1 * CUBE) as f32 + half,
        (cube.2 * CUBE) as f32 + half,
    ];
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let steps = (delta[0].abs().max(delta[1].abs()).max(delta[2].abs()) * 2.0).ceil() as usize;
    for k in 0..=steps {
        let t = k as f32 / steps.max(1) as f32;
        let p = [
            from[0] + delta[0] * t,
            from[1] + delta[1] * t,
            from[2] + delta[2] * t,
        ];
        let (bx, by, bz) = (p[0] as usize, p[1] as usize, p[2] as usize);
        if (bx / CUBE, by / CUBE, bz / CUBE) == cube {
            return true;
        }
        if bx >= g.w || by >= g.h || bz >= g.d || g.class(g.idx(bx, by, bz)) == SOLID {
            return false;
        }
    }
    true
}

/// Walkable routes from the surface (steps up and down of 1 block, swimming).
#[derive(Debug, Default)]
pub(crate) struct Routes {
    /// Floor nodes below ground, and how many of them a route reaches.
    pub(crate) floors: u64,
    pub(crate) reached: u64,
    /// Route length in steps to each feature (`None`: no route).
    pub(crate) to: Vec<Option<u32>>,
    /// Steps from each land column to the nearest entrance (a surface node whose route leads
    /// 16+ blocks below ground); `u32::MAX` if there is none.
    pub(crate) land: Vec<u32>,
    pub(crate) entrances: u64,
}

/// Searches every walkable route from the surface; uses and clears `MARK_B`.
pub(crate) fn routes(g: &mut Grid, features: &[Feature]) -> Routes {
    let index = index(features);
    let mut out = Routes {
        to: vec![None; features.len()],
        ..Routes::default()
    };
    let columns = g.w * g.d;
    let mut entrance = vec![false; columns];
    let below = |g: &Grid, n: usize| g.cells[n] & SKY == 0;
    // Seeds: surface nodes one step from a node below ground; (cell, origin column).
    let mut frontier: Vec<(u32, u32)> = Vec::new();
    for i in 0..g.cells.len() {
        if !node(g, i) {
            continue;
        }
        if below(g, i) {
            out.floors += 1;
        } else if moves(g, i).any(|n| below(g, n)) {
            g.cells[i] |= MARK_B;
            let col = u32::try_from(i % columns).unwrap_or(0);
            frontier.push((u32::try_from(i).unwrap_or(0), col));
        }
    }
    let mut dist = 0u32;
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for &(i, origin) in &frontier {
            let i = i as usize;
            if below(g, i) {
                out.reached += 1;
                let (x, y, z) = g.xyz(i);
                let ground = usize::try_from(g.ground[z * g.w + x]).unwrap_or(0);
                if ground >= y + 16 {
                    entrance[origin as usize] = true;
                }
                let mut seen = FxHashSet::default();
                sight(g, &index, (x, y, z), 1, &mut seen);
                for f in seen {
                    let slot = &mut out.to[f as usize];
                    *slot = Some(slot.map_or(dist, |d| d.min(dist)));
                }
            }
            let found: Vec<usize> = moves(g, i).filter(|&n| below(g, n)).collect();
            for n in found {
                if g.cells[n] & MARK_B == 0 {
                    g.cells[n] |= MARK_B;
                    next.push((u32::try_from(n).unwrap_or(0), origin));
                }
            }
        }
        frontier = next;
        dist += 1;
    }
    for cell in &mut g.cells {
        *cell &= !MARK_B;
    }
    out.entrances = entrance.iter().filter(|e| **e).count() as u64;
    out.land = land_distances(g, &entrance);
    out
}

/// Two-way moves from node `i`: steps to the 4 sides (up or down 1 block), swimming up and
/// down.
fn moves(g: &Grid, i: usize) -> impl Iterator<Item = usize> + '_ {
    let layer = g.w * g.d;
    let swim = g.class(i) == WATER;
    let vertical = [
        (swim && i + layer < g.cells.len()).then(|| i + layer),
        (swim && i >= layer).then(|| i - layer),
    ];
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter_map(move |dir| step(g, i, dir, 1))
        .chain(vertical.into_iter().flatten().filter(move |&n| node(g, n)))
}

/// Chessboard steps from every land column (ground at sea level or above, no water on it) to
/// the nearest entrance column; `u32::MAX` if there is none.
fn land_distances(g: &Grid, entrance: &[bool]) -> Vec<u32> {
    const SEA: i32 = 63;
    let mut dist = vec![u32::MAX; entrance.len()];
    let mut frontier: Vec<usize> = (0..entrance.len()).filter(|&c| entrance[c]).collect();
    for &c in &frontier {
        dist[c] = 0;
    }
    let mut d = 0;
    while !frontier.is_empty() {
        d += 1;
        let mut next = Vec::new();
        for c in frontier {
            let (x, z) = (c % g.w, c / g.w);
            for (dx, _, dz) in around(1, 0) {
                if let (Some(nx), Some(nz)) = (x.checked_add_signed(dx), z.checked_add_signed(dz))
                    && nx < g.w
                    && nz < g.d
                    && dist[nz * g.w + nx] == u32::MAX
                {
                    dist[nz * g.w + nx] = d;
                    next.push(nz * g.w + nx);
                }
            }
        }
        frontier = next;
    }
    let land = |c: usize| {
        let Ok(top) = usize::try_from(g.ground[c]) else {
            return false;
        };
        let (x, z) = (c % g.w, c / g.w);
        g.ymin + super::grid::to_i32(top) >= SEA
            && (top + 1 >= g.h || g.cells[g.idx(x, top + 1, z)] & CLASS != WATER)
    };
    (0..dist.len())
        .filter(|&c| land(c))
        .map(|c| dist[c])
        .collect()
}
