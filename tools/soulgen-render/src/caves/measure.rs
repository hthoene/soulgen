//! The measurements of section 1 of `docs/design/caves.md` on a loaded grid: cave space by
//! depth, openness, connected systems, room cores, water and lava bodies, vertical runs and
//! drops, 128-block tiles, ores exposed to cave air, burning blocks near lava and the air in
//! structure pieces.

use std::collections::BTreeMap;

use rustc_hash::FxHashSet;

use super::grid::{
    AIR, Burns, CLASS, Grid, LAVA, MARK_A, MARK_B, OPEN, OPEN_SHIFT, SKY, SOLID, Tally, WATER,
    cube_key,
};
use super::walk::{Feature, Tier};

/// Openness classes by the shortest open run through a block along X, Y and Z.
pub(crate) const OPENNESS: [&str; 5] = ["noodle", "tunnel", "wide", "room", "hall"];
/// The openness class (1-based) from which air belongs to a room core.
const ROOM: u8 = 4;
/// Depth bands below ground, in blocks.
pub(crate) const DEPTHS: [(usize, usize); 8] = [
    (0, 8),
    (8, 16),
    (16, 32),
    (32, 64),
    (64, 96),
    (96, 128),
    (128, 192),
    (192, usize::MAX),
];
/// Edge of the tiles the regional spread is measured in.
pub(crate) const TILE: usize = 128;
/// The fall beside a floor that counts as an unprotected drop.
pub(crate) const DROP: usize = 20;

/// One 128-block tile: its first column and its counts below ground.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tile {
    /// Grid column of its corner.
    pub(crate) at: (usize, usize),
    pub(crate) underground: u64,
    pub(crate) air: u64,
    pub(crate) water: u64,
    /// Air of openness room or hall.
    pub(crate) rooms: u64,
    /// Columns of dry land, and those whose ground a cave breaks through ([`super::openings`]).
    pub(crate) land: u64,
    pub(crate) broken: u64,
    /// Openings of caves on dry land, and the big ones.
    pub(crate) openings: u64,
    pub(crate) big_openings: u64,
    /// Blocks close below dry ground, and the cave air among them.
    pub(crate) near: u64,
    pub(crate) near_air: u64,
}

impl Tile {
    /// Cave air, in percent of the underground.
    pub(crate) fn air_pct(&self) -> f64 {
        100.0 * ratio(self.air, self.underground)
    }

    /// Room and hall air, in percent of the underground.
    pub(crate) fn rooms_pct(&self) -> f64 {
        100.0 * ratio(self.rooms, self.underground)
    }
}

/// A connected body of cells.
#[derive(Debug, Clone)]
pub(crate) struct Body {
    pub(crate) size: u64,
    /// Lowest and highest block y.
    pub(crate) y: (i32, i32),
    /// Footprint in blocks along X and Z.
    pub(crate) footprint: (usize, usize),
    /// A block of it.
    pub(crate) at: [i32; 3],
}

/// Everything measured on one grid.
#[derive(Debug, Default)]
pub(crate) struct Census {
    pub(crate) underground: u64,
    pub(crate) air: u64,
    pub(crate) water: u64,
    pub(crate) lava: u64,
    /// Per depth band: underground blocks, cave air.
    pub(crate) depth: Vec<(u64, u64)>,
    /// Per 16-block layer from the bottom: block y, underground blocks, air, water, lava.
    pub(crate) layers: Vec<(i32, u64, u64, u64, u64)>,
    /// Cave air per openness class.
    pub(crate) open: [u64; 5],
    /// Vertical open runs of 20+ and 40+ blocks, the longest.
    pub(crate) runs: (u64, u64, usize),
    /// Floor blocks beside a fall of `DROP`+ blocks onto rock.
    pub(crate) drops: u64,
    /// Systems of 6-connected cave air: size, open to the surface; largest first.
    pub(crate) systems: Vec<(u64, bool)>,
    /// Room cores (air of openness room or hall), largest first.
    pub(crate) rooms: Vec<Body>,
    pub(crate) waters: Vec<Body>,
    pub(crate) lavas: Vec<Body>,
    /// Every 128-block tile with underground.
    pub(crate) tiles: Vec<Tile>,
    /// Where caves open to the air on dry land.
    pub(crate) openings: Vec<super::openings::Opening>,
    /// Air, water and lava below ground but open to the sky ([`super::enclose`]): not cave
    /// space.
    pub(crate) open_sky: u64,
    /// Ore blocks touching cave air, by ore (deepslate variants merged).
    pub(crate) exposed: BTreeMap<String, u64>,
    /// Every ore block below ground, by ore (deepslate variants merged).
    pub(crate) ores: BTreeMap<String, u64>,
    /// Per ore and [`TERRAIN`] class of its column: ore blocks below ground, those exposed.
    pub(crate) ores_by_terrain: BTreeMap<(String, usize), (u64, u64)>,
    /// Burning blocks below ground within [`LAVA_REACH`] blocks of lava: cave plants, wood.
    pub(crate) burning_near_lava: [u64; 2],
    /// Per structure: blocks of its pieces below ground and the air among them.
    pub(crate) piece_air: BTreeMap<String, (u64, u64)>,
    /// What the walk census and the route search look for.
    pub(crate) features: Vec<Feature>,
}

fn open_cell(c: u8) -> bool {
    c & SKY == 0 && c & CLASS != SOLID
}

fn class_of(run: usize) -> u8 {
    match run {
        0..=2 => 1,
        3..=5 => 2,
        6..=11 => 3,
        12..=19 => 4,
        _ => 5,
    }
}

/// Lowers the openness of the cells of a run to the class of its length.
fn mark_run(cells: &mut [u8], run: impl Iterator<Item = usize>, len: usize) {
    let k = class_of(len) << OPEN_SHIFT;
    for i in run {
        let c = &mut cells[i];
        let have = *c & OPEN;
        if have == 0 || have > k {
            *c = (*c & !OPEN) | k;
        }
    }
}

/// Open runs along a line of cells `start, start + step, ...` (`count` cells): calls
/// `found(first, len)` for each.
fn runs(
    cells: &[u8],
    start: usize,
    step: usize,
    count: usize,
    mut found: impl FnMut(usize, usize),
) {
    let mut n = 0;
    while n < count {
        if !open_cell(cells[start + n * step]) {
            n += 1;
            continue;
        }
        let first = n;
        while n < count && open_cell(cells[start + n * step]) {
            n += 1;
        }
        found(first, n - first);
    }
}

/// Sets the openness of every open cell and returns the vertical runs `(x, z, first layer,
/// len)` of 20+ blocks.
pub(crate) fn openness(g: &mut Grid, threads: usize) -> Vec<(usize, usize, usize, usize)> {
    let (w, d, h) = (g.w, g.d, g.h);
    let layer = w * d;
    let per = h.div_ceil(threads.max(1));
    std::thread::scope(|scope| {
        for part in g.cells.chunks_mut(layer * per) {
            scope.spawn(move || {
                for slab in part.chunks_mut(layer) {
                    for z in 0..d {
                        let mut found = Vec::new();
                        runs(slab, z * w, 1, w, |f, n| found.push((f, n)));
                        for (f, n) in found {
                            mark_run(slab, (f..f + n).map(|x| z * w + x), n);
                        }
                    }
                    for x in 0..w {
                        let mut found = Vec::new();
                        runs(slab, x, w, d, |f, n| found.push((f, n)));
                        for (f, n) in found {
                            mark_run(slab, (f..f + n).map(|z| z * w + x), n);
                        }
                    }
                }
            });
        }
    });
    let mut tall = Vec::new();
    for z in 0..d {
        for x in 0..w {
            let start = z * w + x;
            let mut found = Vec::new();
            runs(&g.cells, start, layer, h, |f, n| found.push((f, n)));
            for (f, n) in found {
                mark_run(&mut g.cells, (f..f + n).map(|y| start + y * layer), n);
                if n >= DROP {
                    tall.push((x, z, f, n));
                }
            }
        }
    }
    tall
}

/// Flood fills from `start` over cells passing `take`, marking them with `mark`; calls
/// `visit(cell)` for each and `touch(neighbour byte)` for every neighbour looked at.
#[expect(clippy::too_many_arguments, reason = "the fill and its two callbacks")]
fn fill(
    g: &mut Grid,
    start: usize,
    mark: u8,
    take: impl Fn(u8) -> bool,
    stack: &mut Vec<u32>,
    mut visit: impl FnMut(usize),
    mut touch: impl FnMut(u8),
) {
    let (w, d, h) = (g.w, g.d, g.h);
    let layer = w * d;
    g.cells[start] |= mark;
    stack.clear();
    stack.push(u32::try_from(start).unwrap_or(0));
    while let Some(i) = stack.pop() {
        let i = i as usize;
        visit(i);
        let (x, y, z) = (i % w, i / layer, (i / w) % d);
        let near = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (z > 0).then(|| i - w),
            (z + 1 < d).then(|| i + w),
            (y > 0).then(|| i - layer),
            (y + 1 < h).then(|| i + layer),
        ];
        for n in near.into_iter().flatten() {
            let c = g.cells[n];
            touch(c);
            if c & mark == 0 && take(c) {
                g.cells[n] |= mark;
                stack.push(u32::try_from(n).unwrap_or(0));
            }
        }
    }
}

/// The shape of a body being filled.
struct Shape {
    size: u64,
    lo: [usize; 3],
    hi: [usize; 3],
    at: usize,
    cubes: FxHashSet<u32>,
}

impl Shape {
    fn new(at: usize) -> Self {
        Self {
            size: 0,
            lo: [usize::MAX; 3],
            hi: [0; 3],
            at,
            cubes: FxHashSet::default(),
        }
    }

    fn add(&mut self, g: &Grid, i: usize) {
        let (x, y, z) = g.xyz(i);
        self.size += 1;
        for (k, v) in [x, y, z].into_iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
        self.cubes.insert(cube_key(g, x, y, z));
    }

    fn body(&self, g: &Grid) -> Body {
        let ymin = g.ymin;
        Body {
            size: self.size,
            y: (
                ymin + super::grid::to_i32(self.lo[1]),
                ymin + super::grid::to_i32(self.hi[1]),
            ),
            footprint: (self.hi[0] + 1 - self.lo[0], self.hi[2] + 1 - self.lo[2]),
            at: g.block(self.at),
        }
    }

    fn feature(&self, g: &Grid, tier: Tier, kind: &'static str) -> Feature {
        let mut cubes: Vec<u32> = self.cubes.iter().copied().collect();
        cubes.sort_unstable();
        Feature {
            tier,
            kind,
            size: self.size,
            at: g.block(self.at),
            cubes,
        }
    }
}

/// Measures everything of section 1 on `g`; sets and clears the fill marks.
#[expect(
    clippy::too_many_lines,
    reason = "one pass of fills, body kind by body kind"
)]
pub(crate) fn census(g: &mut Grid, tally: &Tally, threads: usize) -> Census {
    let (mut c, tall) = volume(g, threads);
    c.runs = (
        tall.len() as u64,
        tall.iter().filter(|t| t.3 >= 40).count() as u64,
        tall.iter().map(|t| t.3).max().unwrap_or(0),
    );
    c.drops = (0..g.cells.len())
        .filter(|&i| fall_beside(g, i) >= DROP)
        .count() as u64;
    let mut stack = Vec::new();
    for start in 0..g.cells.len() {
        let cell = g.cells[start];
        if cell & (MARK_A | SKY | CLASS) == AIR {
            let (mut size, mut open) = (0, false);
            let take = |c: u8| c & (SKY | CLASS) == AIR;
            fill(
                g,
                start,
                MARK_A,
                take,
                &mut stack,
                |_| size += 1,
                |n| {
                    open |= n & SKY != 0;
                },
            );
            c.systems.push((size, open));
        }
        if cell & (MARK_B | SKY | CLASS) == AIR && (cell & OPEN) >> OPEN_SHIFT >= ROOM {
            let mut shape = Shape::new(start);
            let take = |c: u8| c & (SKY | CLASS) == AIR && (c & OPEN) >> OPEN_SHIFT >= ROOM;
            let mut visited = Vec::new();
            fill(
                g,
                start,
                MARK_B,
                take,
                &mut stack,
                |i| visited.push(i),
                |_| {},
            );
            for i in visited {
                shape.add(g, i);
            }
            c.rooms.push(shape.body(g));
        }
        for (class, list) in [(WATER, &mut c.waters), (LAVA, &mut c.lavas)] {
            if cell & (MARK_A | SKY | CLASS) != class {
                continue;
            }
            let mut visited = Vec::new();
            let take = |c: u8| c & (SKY | CLASS) == class;
            fill(
                g,
                start,
                MARK_A,
                take,
                &mut stack,
                |i| visited.push(i),
                |_| {},
            );
            let mut shape = Shape::new(start);
            let layer = g.w * g.d;
            // The open surface by the openness of the air above: any, 6+ wide, room-sized.
            let mut surface = [0u64; 3];
            for i in visited {
                shape.add(g, i);
                if i + layer < g.cells.len() && g.under(i + layer, AIR) {
                    let above = (g.cells[i + layer] & OPEN) >> OPEN_SHIFT;
                    surface[0] += 1;
                    surface[1] += u64::from(above >= 3);
                    surface[2] += u64::from(above >= ROOM);
                }
            }
            let water = class == WATER;
            let tier = match (water, surface[0], surface[1], surface[2]) {
                (true, _, _, 10_000..) => Some((Tier::Legendary, "underground sea")),
                (true, _, _, 400..) => Some((Tier::Highlight, "underground lake")),
                (false, _, _, 400..) => Some((Tier::Highlight, "lava lake")),
                (true, _, 64.., _) => Some((Tier::Notable, "pool")),
                (false, _, 64.., _) => Some((Tier::Notable, "lava pond")),
                (true, 4.., _, _) => Some((Tier::Small, "puddle")),
                (false, 4.., _, _) => Some((Tier::Small, "lava pool")),
                _ => None,
            };
            if let Some((tier, kind)) = tier {
                c.features.push(shape.feature(g, tier, kind));
            }
            list.push(shape.body(g));
        }
    }
    for cell in &mut g.cells {
        *cell &= !MARK_B;
    }
    halls(g, &mut stack, &mut c.features);
    for cell in &mut g.cells {
        *cell &= !(MARK_A | MARK_B);
    }
    c.systems.sort_unstable_by_key(|s| std::cmp::Reverse(s.0));
    for list in [&mut c.rooms, &mut c.waters, &mut c.lavas] {
        list.sort_unstable_by_key(|b| std::cmp::Reverse(b.size));
    }
    exposure(g, tally, &mut c);
    near_lava(g, tally, &mut c);
    piece_air(g, tally, &mut c);
    c.features.extend(super::walk::shafts(g, &tall));
    c.features.extend(super::walk::dressing(g, tally));
    c
}

/// Great halls and vast caverns: cores of hall air (20+ blocks open along X, Y and Z), as wide
/// and high as the plan's great halls (60+ across both ways, 25+ high) or vast caverns.
fn halls(g: &mut Grid, stack: &mut Vec<u32>, features: &mut Vec<Feature>) {
    let hall = |c: u8| c & (SKY | CLASS) == AIR && (c & OPEN) >> OPEN_SHIFT >= 5;
    for start in 0..g.cells.len() {
        let cell = g.cells[start];
        if cell & MARK_B != 0 || !hall(cell) {
            continue;
        }
        let mut visited = Vec::new();
        fill(g, start, MARK_B, hall, stack, |i| visited.push(i), |_| {});
        if visited.len() < 20_000 {
            continue;
        }
        let mut shape = Shape::new(start);
        for i in visited {
            shape.add(g, i);
        }
        let across = (shape.hi[0] + 1 - shape.lo[0]).min(shape.hi[2] + 1 - shape.lo[2]);
        let high = shape.hi[1] + 1 - shape.lo[1];
        let kind = match (shape.size, across, high) {
            (1_000_000.., 150.., 40..) => Some((Tier::Legendary, "vast cavern")),
            (_, 60.., 25..) => Some((Tier::Highlight, "great hall")),
            _ => None,
        };
        if let Some((tier, kind)) = kind {
            features.push(shape.feature(g, tier, kind));
        }
    }
}

/// Marks the open-sky blocks below ground ([`super::enclose`]) and the openness of every cave
/// block, and counts the cave space by class, depth band, layer, openness and tile; also
/// returns the vertical runs of [`openness`].
pub(crate) fn volume(g: &mut Grid, threads: usize) -> (Census, Vec<(usize, usize, usize, usize)>) {
    let mut c = Census {
        depth: vec![(0, 0); DEPTHS.len()],
        open_sky: super::enclose::enclose(g, threads),
        ..Census::default()
    };
    let tall = openness(g, threads);
    volumes(g, &mut c);
    c.openings = super::openings::measure(g, &mut c.tiles);
    (c, tall)
}

/// Totals by class, depth band, layer, openness and tile.
fn volumes(g: &Grid, c: &mut Census) {
    let (tw, td) = (g.w.div_ceil(TILE), g.d.div_ceil(TILE));
    let mut tiles: Vec<Tile> = (0..tw * td)
        .map(|t| Tile {
            at: (t % tw * TILE, t / tw * TILE),
            ..Tile::default()
        })
        .collect();
    for y in 0..g.h {
        let mut layer = (0u64, 0u64, 0u64, 0u64);
        for z in 0..g.d {
            for x in 0..g.w {
                let cell = g.cells[g.idx(x, y, z)];
                if cell & SKY != 0 {
                    continue;
                }
                let class = cell & CLASS;
                let depth = usize::try_from(g.ground[z * g.w + x]).unwrap_or(0) - y;
                let band = DEPTHS.iter().position(|b| depth < b.1).unwrap_or(0);
                let tile = &mut tiles[(z / TILE) * tw + x / TILE];
                layer.0 += 1;
                c.depth[band].0 += 1;
                tile.underground += 1;
                match class {
                    AIR => {
                        layer.1 += 1;
                        c.depth[band].1 += 1;
                        tile.air += 1;
                        let k = (cell & OPEN) >> OPEN_SHIFT;
                        if let Some(slot) = c.open.get_mut(usize::from(k.max(1) - 1)) {
                            *slot += 1;
                        }
                        tile.rooms += u64::from(k >= ROOM);
                    }
                    WATER => {
                        layer.2 += 1;
                        tile.water += 1;
                    }
                    LAVA => layer.3 += 1,
                    _ => {}
                }
            }
        }
        c.underground += layer.0;
        c.air += layer.1;
        c.water += layer.2;
        c.lava += layer.3;
        let at = g.ymin + super::grid::to_i32(y / 16 * 16);
        match c.layers.last_mut() {
            Some(l) if l.0 == at => {
                l.1 += layer.0;
                l.2 += layer.1;
                l.3 += layer.2;
                l.4 += layer.3;
            }
            _ => c.layers.push((at, layer.0, layer.1, layer.2, layer.3)),
        }
    }
    c.tiles = tiles.into_iter().filter(|t| t.underground > 0).collect();
}

#[expect(
    clippy::cast_precision_loss,
    reason = "block counts stay far below 2^52"
)]
pub(crate) fn ratio(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        part as f64 / total as f64
    }
}

/// Terrain classes by the height of a column's ground: below this Y, the name. Mountains lay
/// more ore bare than lowland in Vanilla too, so exposure compares like with like per class.
pub(crate) const TERRAIN: [(i32, &str); 3] =
    [(96, "lowland"), (160, "hills"), (i32::MAX, "mountains")];

/// Ore blocks below ground and those with a face to cave air.
fn exposure(g: &Grid, tally: &Tally, c: &mut Census) {
    for &(i, id) in &tally.ores {
        let i = i as usize;
        let exposed = g.neighbours(i).any(|n| g.under(n, AIR));
        let (x, _, z) = g.xyz(i);
        let ground = g.ymin + i32::from(g.ground[z * g.w + x]);
        let terrain = TERRAIN.iter().position(|t| ground < t.0).unwrap_or(0);
        let name = tally
            .block_names
            .get(usize::from(id))
            .map_or("?", String::as_str);
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        let name = name.strip_prefix("deepslate_").unwrap_or(name);
        *c.ores.entry(name.to_owned()).or_default() += 1;
        let classed = c
            .ores_by_terrain
            .entry((name.to_owned(), terrain))
            .or_default();
        classed.0 += 1;
        classed.1 += u64::from(exposed);
        if exposed {
            *c.exposed.entry(name.to_owned()).or_default() += 1;
        }
    }
}

/// How near to lava a burning block counts, in blocks (`docs/design/caves.md`, section 6).
pub(crate) const LAVA_REACH: i32 = 8;

/// Burning blocks below ground with lava within [`LAVA_REACH`] blocks.
fn near_lava(g: &Grid, tally: &Tally, c: &mut Census) {
    let bucket = |p: [i32; 3]| p.map(|v| v.div_euclid(LAVA_REACH));
    let mut lava: FxHashSet<[i32; 3]> = FxHashSet::default();
    for i in (0..g.cells.len()).filter(|&i| g.under(i, LAVA)) {
        lava.insert(bucket(g.block(i)));
    }
    if lava.is_empty() {
        return;
    }
    let r = LAVA_REACH;
    for &(i, burns) in &tally.burning {
        let p = g.block(i as usize);
        let b = bucket(p);
        let near_bucket = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| (-1..=1).any(|dz| lava.contains(&[b[0] + dx, b[1] + dy, b[2] + dz])))
        });
        let lava_at = |q: [i32; 3]| {
            let (x, y, z) = (q[0] - g.x0, q[1] - g.ymin, q[2] - g.z0);
            let (Ok(x), Ok(y), Ok(z)) =
                (usize::try_from(x), usize::try_from(y), usize::try_from(z))
            else {
                return false;
            };
            x < g.w && y < g.h && z < g.d && g.under(g.idx(x, y, z), LAVA)
        };
        let near = near_bucket
            && (-r..=r).any(|dx| {
                (-r..=r).any(|dy| {
                    (-r..=r).any(|dz| {
                        dx * dx + dy * dy + dz * dz <= r * r
                            && lava_at([p[0] + dx, p[1] + dy, p[2] + dz])
                    })
                })
            });
        if near {
            c.burning_near_lava[usize::from(burns == Burns::Wood)] += 1;
        }
    }
}

/// The blocks below ground in the area's structure pieces and the air among them.
fn piece_air(g: &Grid, tally: &Tally, c: &mut Census) {
    for (name, min, max) in &tally.pieces {
        let lo = |a: usize, o: i32, n: usize| usize::try_from(min[a] - o).unwrap_or(0).min(n);
        let hi = |a: usize, o: i32, n: usize| usize::try_from(max[a] - o + 1).unwrap_or(0).min(n);
        let e = c.piece_air.entry(name.clone()).or_default();
        for y in lo(1, g.ymin, g.h)..hi(1, g.ymin, g.h) {
            for z in lo(2, g.z0, g.d)..hi(2, g.z0, g.d) {
                for x in lo(0, g.x0, g.w)..hi(0, g.x0, g.w) {
                    let i = g.idx(x, y, z);
                    if g.cells[i] & SKY == 0 {
                        e.0 += 1;
                        e.1 += u64::from(g.class(i) == AIR);
                    }
                }
            }
        }
    }
}

/// A floor of cave air (rock below, air above): the longest fall onto rock beside it (0 if
/// none, or if it ends in water or leaves the grid).
pub(crate) fn fall_beside(g: &Grid, i: usize) -> usize {
    let layer = g.w * g.d;
    if !g.under(i, AIR) || i < layer || g.class(i - layer) != SOLID {
        return 0;
    }
    let (x, y, z) = g.xyz(i);
    let near = [
        (x > 0).then(|| i - 1),
        (x + 1 < g.w).then(|| i + 1),
        (z > 0).then(|| i - g.w),
        (z + 1 < g.d).then(|| i + g.w),
    ];
    let mut longest = 0;
    for n in near.into_iter().flatten() {
        if g.class(n) != AIR || g.class(n - layer) != AIR {
            continue;
        }
        let mut fall = 0;
        let mut at = n - layer;
        while g.class(at) == AIR && at >= layer && fall <= y {
            fall += 1;
            at -= layer;
        }
        if g.class(at) == SOLID && g.cells[at] & SKY == 0 {
            longest = longest.max(fall);
        }
    }
    longest
}
