//! Paths through jungles: a network of narrow trails winding through the trees, and the
//! undergrowth they wind through.
//!
//! The network joins junctions, one per square cell of [`PathsOptions::spacing`] blocks at a
//! jittered point (in a clearing where the cell holds one), to some of their neighbours: the
//! links come and go in slow waves, so the network is dense in one place, falls apart into
//! lone trails in another and leaves stretches untouched. Each link meanders in a smooth curve
//! with a small wiggle, its tread a little wider or narrower along the way.
//!
//! In the populate step the paths are drawn on the area as a distance field ([`Lanes`]):
//! trunks and bushes keep off them, the own chunk's columns get their tread (coarse dirt,
//! podzol, rooted dirt, moss, gravel in patches; a ramp block where the path climbs two blocks),
//! ferns and bushes along their border and in the undergrowth, and the paths the chunk's trees
//! may reach are cut free of leaves, vines and plants to head height. Paths keep off the building
//! ground of structures and stop at water. Everything is a pure function of the seed and the
//! position, so the same paths cross chunk borders whichever chunk is populated first.

use std::f64::consts::{PI, TAU};

use soulgen_config::Problems;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::tree::{self, Canvas, Kinds, Layer, Spot};
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::blocks;
use super::variety::Discs;

soulgen_config::options! {
    /// A block of a path's tread with its share.
    pub struct TreadBlock {
        /// The block state, e.g. `minecraft:coarse_dirt`.
        pub block: String = String::new();
        /// Its share of the tread, relative to the other blocks'.
        pub share: f64 = 1.0, 0.0..=1.0;
    }
}

soulgen_config::options! {
    /// Paths through jungles: narrow trails kept free of trees, and the undergrowth they wind
    /// through.
    pub struct PathsOptions {
        /// Whether jungles get paths and undergrowth.
        pub enabled: bool = true;
        /// The biomes with paths and undergrowth.
        pub biomes: Vec<String> = ["jungle", "bamboo_jungle", "sparse_jungle"]
            .iter()
            .map(|b| format!("minecraft:{b}"))
            .collect();
        /// Mean distance between the junctions of the network, in blocks.
        pub spacing: i32 = 44, 32..=512;
        /// Share of neighbouring junctions joined by a path, `0..=1`; it varies in slow waves.
        /// Below about 0.5 the network falls apart into separate trails.
        pub links: f64 = 0.6, 0.0..=1.0;
        /// Mean width of the tread, in blocks.
        pub width: f64 = 2.4, 1.0..=6.0;
        /// How far paths swing out from a straight line, as a share of their length.
        pub meander: f64 = 0.22, 0.0..=0.4;
        /// How far trunks keep from the edge of a path, in blocks; giants on buttress roots
        /// keep 4 more.
        pub clearance: i32 = 1, 0..=8;
        /// Whether junctions lie in the jungle's clearings where a cell holds one, so that paths
        /// lead through the glades.
        pub clearings: bool = true;
        /// The blocks of the tread, mixed in patches.
        pub tread: Vec<TreadBlock> = vec![
            tread("coarse_dirt", 0.35),
            tread("podzol[snowy=false]", 0.25),
            tread("rooted_dirt", 0.15),
            tread("moss_block", 0.15),
            tread("gravel", 0.1),
        ];
        /// Share of the border of a path with a fern or bush, `0..=1`.
        pub border: f64 = 0.3, 0.0..=1.0;
        /// Share of the open forest floor of the biomes with a fern or bush, `0..=1`.
        pub undergrowth: f64 = 0.12, 0.0..=1.0;
    }
}

/// How far the trunk of a tree keeps from the edge of a path with `clearance`, in blocks.
fn margin(clearance: i32, giant: bool) -> f32 {
    let extra = if giant { GIANT_MARGIN } else { 0 };
    #[expect(clippy::cast_precision_loss, reason = "small margins")]
    let margin = (clearance + extra) as f32;
    margin + 0.5
}

fn tread(block: &str, share: f64) -> TreadBlock {
    TreadBlock {
        block: format!("minecraft:{block}"),
        share,
    }
}

/// Checks the path options at `at`.
pub(super) fn rules(options: &PathsOptions, at: &str, problems: &mut Problems) {
    for (i, biome) in options.biomes.iter().enumerate() {
        if !biome.contains(':') {
            problems.push(
                &format!("{at}.biomes[{i}]"),
                format_args!("{biome:?} is not a biome key such as \"minecraft:jungle\""),
            );
        }
    }
    for (i, entry) in options.tread.iter().enumerate() {
        if !entry.block.contains(':') {
            problems.push(
                &format!("{at}.tread[{i}].block"),
                format_args!(
                    "{:?} is not a block state such as \"minecraft:coarse_dirt\"",
                    entry.block
                ),
            );
        }
    }
    if options.enabled && options.tread.iter().all(|t| t.share <= 0.0) {
        problems.push(
            &format!("{at}.tread"),
            "no block with a share above 0".to_owned(),
        );
    }
}

/// Side of the area a populate step works on (3×3 chunks), in blocks.
const AREA: i32 = 48;
/// Columns of the area.
const COLUMNS: usize = (AREA * AREA) as usize;
/// Side of the biome cells, in blocks, and cells along the area's side.
const CELL: i32 = 4;
const CELLS: i32 = AREA / CELL;
/// How far beyond a path's edge the distance field is exact, in blocks: the margin of bushes
/// beside a path. Farther columns read as [`FAR`]; trunks keeping farther off are measured
/// exactly.
const FIELD_MARGIN: f32 = 3.0;
/// A distance standing for "no path near".
const FAR: f32 = f32::MAX;
/// The most links reaching one area, and the most points of their pieces.
const MAX_LINKS: usize = 64;
const MAX_POINTS: usize = 1024;
/// Junctions along each side of the cells whose links may reach an area.
const JUNCTIONS: usize = 16;
/// Length of the pieces a link is drawn in, in blocks, and the most pieces of a link.
const PIECE: f64 = 6.0;
const MAX_PIECES: usize = 32;
/// Size and wavelength of a link's small wiggle, in blocks.
const WIGGLE: f64 = 1.5;
const WIGGLE_WAVE: f64 = 18.0;
/// Wavelength of the changes in a path's width, in blocks.
const WIDTH_WAVE: f64 = 23.0;
/// Wavelength of the waves in the links' density, in junction cells.
const LINK_WAVE: f64 = 6.0;
/// Share of junction cells joined across one diagonal, relative to [`PathsOptions::links`].
const DIAGONAL: f64 = 0.3;
/// Size of the patches of one tread block, in blocks.
const TREAD_PATCH: f64 = 6.0;
/// How far past a path's edge its tread frays, in blocks, and the share of those columns.
const FRAY: f32 = 0.6;
const FRAY_SHARE: f64 = 0.35;
/// How far past a path's edge its border reaches, in blocks.
const BORDER: f32 = 1.6;
/// Blocks cut free above a path's tread.
const HEADROOM: i32 = 4;
/// How far beyond their chunk trees reach below head height (bushes, low crowns, vines), in
/// blocks: the paths a chunk cuts free.
const CUT_REACH: i32 = 10;
/// The highest step a ramp block evens out, in blocks.
const RAMP_STEP: i32 = 3;
/// The step to a neighbour that makes a column a cliff edge, in blocks: the least height of
/// the cliffs whose faces nature dresses (`nature.cliffs.min_height`).
const CLIFF: i32 = 4;
/// The four sides of a column.
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// Extra distance from a path of trunks with buttress roots and lone trees, in blocks.
const GIANT_MARGIN: i32 = 4;

/// The paths of a world.
#[derive(Debug)]
pub(super) struct Paths {
    seed: u64,
    spacing: i32,
    links: f64,
    half_width: f64,
    meander: f64,
    clearance: i32,
    /// How far trunks keep from a path at most, in blocks.
    reach: f32,
    /// Per biome id: whether it has paths.
    biomes: Vec<bool>,
    /// The clearings junctions lie in, with the share of cells holding one in the paths'
    /// biomes.
    clearings: Option<(Discs, f64)>,
    /// The tread blocks with their cumulative shares (`0..=1`) and whether they fall.
    tread: Vec<(f64, BlockId, bool)>,
    /// A tread block that does not fall, for ramps and over hollows.
    firm: BlockId,
    border: f64,
    undergrowth: f64,
    /// The plants of borders and undergrowth.
    plants: [BlockId; 3],
    air: BlockId,
}

impl Paths {
    /// The paths of `options`, `None` if they are switched off; junctions lie in `clearings`
    /// where they may.
    pub(super) fn new(
        options: &PathsOptions,
        seed: u64,
        resolver: &dyn Resolver,
        clearings: Option<&Discs>,
    ) -> soulgen_core::Result<Option<Self>> {
        if !options.enabled {
            return Ok(None);
        }
        let mut biomes = Vec::new();
        for name in &options.biomes {
            let id = resolver
                .biome(name)
                .map_err(|e| soulgen_core::Error::Config(format!("trees.paths.biomes: {e}")))?
                .0 as usize;
            if biomes.len() <= id {
                biomes.resize(id + 1, false);
            }
            if let Some(slot) = biomes.get_mut(id) {
                *slot = true;
            }
        }
        let total: f64 = options.tread.iter().map(|t| t.share).sum();
        let mut tread = Vec::new();
        let mut sum = 0.0;
        for entry in options.tread.iter().filter(|t| t.share > 0.0) {
            sum += entry.share / total;
            let block = resolver
                .block(&entry.block)
                .map_err(|e| soulgen_core::Error::Config(format!("trees.paths.tread: {e}")))?;
            tread.push((sum, block, false));
        }
        let clearings = clearings.filter(|_| options.clearings).and_then(|d| {
            let chance = biomes
                .iter()
                .enumerate()
                .filter(|&(_, &on)| on)
                .map(|(id, _)| d.chance(u32::try_from(id).unwrap_or(u32::MAX)))
                .fold(0.0, f64::max);
            (chance > 0.0).then(|| (d.clone(), chance))
        });
        Ok(Some(Self {
            seed,
            spacing: options.spacing,
            links: options.links,
            half_width: options.width / 2.0,
            meander: options.meander,
            clearance: options.clearance,
            reach: margin(options.clearance, true),
            biomes,
            clearings,
            tread,
            firm: blocks::block(resolver, "coarse_dirt", "")?,
            border: options.border,
            undergrowth: options.undergrowth,
            plants: [
                blocks::block(resolver, "fern", "")?,
                blocks::block(resolver, "fern", "")?,
                blocks::block(resolver, "bush", "")?,
            ],
            air: blocks::block(resolver, "air", "")?,
        }))
    }

    /// Makes the tread blocks known to trees (as soil where they do not know them) and notes
    /// which of them fall.
    pub(super) fn add_kinds(&mut self, kinds: &mut Kinds) {
        for (_, block, loose) in &mut self.tread {
            if kinds.spot(*block) == Spot::Other {
                kinds.add(*block, Spot::Soil, 0);
            }
            *loose = kinds.spot(*block) == Spot::Sand;
        }
        if let Some(&(_, block, false)) = self.tread.iter().find(|t| !t.2) {
            self.firm = block;
        }
    }

    /// Whether biome `biome` has paths.
    pub(super) fn holds(&self, biome: u32) -> bool {
        self.biomes.get(biome as usize).copied().unwrap_or(false)
    }

    /// How far the trunk of a tree keeps from the edge of a path, in blocks: more for giants.
    pub(super) fn margin(&self, giant: bool) -> f32 {
        margin(self.clearance, giant)
    }

    /// The junction of cell `(i, j)`.
    fn junction(&self, i: i32, j: i32) -> [f64; 2] {
        let s = f64::from(self.spacing);
        let (x0, z0) = (f64::from(i) * s, f64::from(j) * s);
        if let Some((discs, chance)) = &self.clearings {
            #[expect(clippy::cast_possible_truncation, reason = "block coordinates")]
            let area = [
                x0 as i32,
                z0 as i32,
                (x0 + s) as i32 - 1,
                (z0 + s) as i32 - 1,
            ];
            if let Some(p) = discs.centred_in(area, *chance) {
                // Beside the middle, where a lone tree may stand.
                let angle = hash::unit(mix64(p.seed ^ 0x9a7)) * TAU;
                let r = p.r * 0.5;
                let at = [
                    f64::from(p.x) + r * angle.cos(),
                    f64::from(p.z) + r * angle.sin(),
                ];
                if at[0] >= x0 && at[0] < x0 + s && at[1] >= z0 && at[1] < z0 + s {
                    return at;
                }
            }
        }
        let h = hash::at2(self.seed, i, j);
        [
            x0 + s * (0.15 + 0.7 * hash::unit(h)),
            z0 + s * (0.15 + 0.7 * hash::unit(mix64(h ^ 0x2))),
        ]
    }

    /// The links owned by junction `(i, j)`, with the junctions of `at`: east, south and one
    /// diagonal of its cell.
    fn links_of(&self, (i, j): (i32, i32), at: impl Fn(i32, i32) -> [f64; 2], out: &mut Lanes) {
        let h = hash::at2(self.seed ^ 0x11e, i, j);
        let wave = gradient2(
            self.seed ^ 0x3a1,
            f64::from(i) / LINK_WAVE,
            f64::from(j) / LINK_WAVE,
        );
        let chance = (self.links * (1.0 + 1.2 * wave)).clamp(0.0, 1.0);
        let link = |salt: u64, a: [f64; 2], b: [f64; 2]| {
            Link::new(a, b, mix64(h ^ salt), (self.half_width, self.meander))
        };
        let from = at(i, j);
        if hash::unit(mix64(h ^ 0xe)) < chance {
            out.add(&link(0xe, from, at(i + 1, j)));
        }
        if hash::unit(mix64(h ^ 0x5)) < chance {
            out.add(&link(0x5, from, at(i, j + 1)));
        }
        if hash::unit(mix64(h ^ 0xd)) < chance * DIAGONAL {
            if h & 1 == 0 {
                out.add(&link(0xd, from, at(i + 1, j + 1)));
            } else {
                out.add(&link(0xd, at(i + 1, j), at(i, j + 1)));
            }
        }
    }

    /// The paths of the area of `c`, `None` if no biome of the area has paths.
    pub(super) fn lanes(
        &self,
        c: &Canvas<'_, '_>,
        model: Option<&dyn WorldModel>,
    ) -> Option<Lanes> {
        let (x0, z0, width) = c.bounds();
        if width != AREA {
            return None;
        }
        let mut lanes = Lanes {
            x0,
            z0,
            reach: self.reach,
            points: [[0.0; 3]; MAX_POINTS],
            used: 0,
            links: [([0.0; 4], 0, 0); MAX_LINKS],
            count: 0,
            edge: [FAR; COLUMNS],
            open: [false; (CELLS * CELLS) as usize],
        };
        let (min_y, max_y) = c.y_range();
        let mut any = false;
        for (i, open) in lanes.open.iter_mut().enumerate() {
            let i = i32::try_from(i).unwrap_or(0);
            let (x, z) = (x0 + i % CELLS * CELL, z0 + i / CELLS * CELL);
            *open = (min_y..=max_y)
                .rev()
                .step_by(32)
                .any(|y| c.biome(x, y, z).is_some_and(|b| self.holds(b)));
            any |= *open;
        }
        if !any {
            return None;
        }
        // A link of junction cell (i, j) stays within cells i..=i + 1 and j..=j + 1 but for
        // its swing; the links of the cells i0..=i1 by j0..=j1 may reach the area.
        let s = f64::from(self.spacing);
        let reach =
            1.5 * self.meander * s * 2.9 + WIGGLE + self.half_width * 1.25 + f64::from(self.reach);
        #[expect(clippy::cast_possible_truncation, reason = "junction cells")]
        let cell = |v: i32, by: f64| ((f64::from(v) + by) / s).floor() as i32;
        let (i0, j0) = (cell(x0, -reach) - 2, cell(z0, -reach) - 2);
        let (i1, j1) = (cell(x0 + AREA, reach), cell(z0 + AREA, reach));
        // The junctions of the cells, each computed once.
        let mut junctions = [[0.0; 2]; JUNCTIONS * JUNCTIONS];
        for (k, slot) in junctions.iter_mut().enumerate() {
            let (di, dj) = (k % JUNCTIONS, k / JUNCTIONS);
            let (i, j) = (
                i0 + i32::try_from(di).unwrap_or(0),
                j0 + i32::try_from(dj).unwrap_or(0),
            );
            if i <= i1 + 1 && j <= j1 + 1 {
                *slot = self.junction(i, j);
            }
        }
        let at = |i: i32, j: i32| {
            let (di, dj) = (usize::try_from(i - i0).ok(), usize::try_from(j - j0).ok());
            match (di, dj) {
                (Some(di), Some(dj)) if di < JUNCTIONS && dj < JUNCTIONS => junctions
                    .get(dj * JUNCTIONS + di)
                    .copied()
                    .unwrap_or_else(|| self.junction(i, j)),
                _ => self.junction(i, j),
            }
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                self.links_of((i, j), at, &mut lanes);
            }
        }
        lanes.draw();
        lanes.keep_off_sites(model);
        Some(lanes)
    }

    /// Grows the paths in chunk `(cx, cz)` of `c`: the tread, ramps, border and undergrowth of
    /// its columns, then cuts the paths its trees reach free to head height. Paths and plants
    /// keep off rock features and cliff edges, where the cliffs' gardens grow.
    pub(super) fn grow(&self, c: &mut Canvas<'_, '_>, lanes: &Lanes, cx: i32, cz: i32) {
        let mut levels = Levels::new(lanes.x0, lanes.z0);
        // Ground of the chunk's tread columns, all read before any ramp is set.
        let mut tread = [None::<i32>; 256];
        for (i, slot) in tread.iter_mut().enumerate() {
            let i = i32::try_from(i).unwrap_or(0);
            let (x, z) = (cx * 16 + i % 16, cz * 16 + i / 16);
            if !lanes.open_at(x, z) || c.cleared(x, z, 1) {
                continue;
            }
            let e = lanes.field(x, z);
            let on = self.on_tread(e, x, z);
            let h = hash::at2(self.seed ^ 0x9ad, x, z);
            let share = if e <= BORDER {
                self.border
            } else {
                self.undergrowth
            };
            if !on && hash::unit(h) >= share {
                continue;
            }
            let Some(y) = levels.get(self, c, x, z) else {
                continue;
            };
            if levels.steep(self, c, x, z, y) {
                continue;
            }
            match c.spot(x, y, z) {
                Spot::Soil | Spot::Mud if on => *slot = Some(y),
                Spot::Soil if !on => self.plant(c, [x, y, z], h),
                _ => {}
            }
        }
        for (i, &y) in tread.iter().enumerate() {
            let Some(y) = y else {
                continue;
            };
            let (lx, lz) = (
                i32::try_from(i % 16).unwrap_or(0),
                i32::try_from(i / 16).unwrap_or(0),
            );
            let (x, z) = (cx * 16 + lx, cz * 16 + lz);
            let block = self.tread_block(x, z);
            let below = c.spot(x, y - 1, z);
            let block = if block.2 && (below.is_open() || below == Spot::Water) {
                self.firm
            } else {
                block.1
            };
            c.place(x, y, z, block, Layer::Tread);
            // A ramp where the path climbs 2 or 3 blocks within the chunk, unless it would
            // make a step down to a neighbour higher than that.
            let up = SIDES
                .iter()
                .filter(|&&(dx, dz)| (0..16).contains(&(lx + dx)) && (0..16).contains(&(lz + dz)))
                .filter_map(|&(dx, dz)| {
                    let n = usize::try_from((lz + dz) * 16 + lx + dx).ok()?;
                    tread.get(n).copied().flatten()
                })
                .map(|n| n - y)
                .max()
                .unwrap_or(0);
            let drop = SIDES
                .iter()
                .filter_map(|&(dx, dz)| levels.get(self, c, x + dx, z + dz))
                .map(|n| y - n)
                .max()
                .unwrap_or(0);
            if (2..=RAMP_STEP).contains(&up) && drop < RAMP_STEP {
                c.place(x, y + 1, z, self.firm, Layer::Rock);
            }
        }
        self.cut(c, lanes, &mut levels, (cx, cz));
    }

    /// Cuts leaves, vines and plants off the tread of the paths within [`CUT_REACH`] of chunk
    /// `(cx, cz)` to head height: after its trees, wherever they reached below head height.
    fn cut(
        &self,
        c: &mut Canvas<'_, '_>,
        lanes: &Lanes,
        levels: &mut Levels,
        (cx, cz): (i32, i32),
    ) {
        for z in cz * 16 - CUT_REACH..cz * 16 + 16 + CUT_REACH {
            for x in cx * 16 - CUT_REACH..cx * 16 + 16 + CUT_REACH {
                let e = lanes.field(x, z);
                if !self.on_tread(e, x, z) || !lanes.open_at(x, z) || c.cleared(x, z, 1) {
                    continue;
                }
                let Some(y) = levels.get(self, c, x, z) else {
                    continue;
                };
                if levels.steep(self, c, x, z, y) {
                    continue;
                }
                // Above a ramp too: the ramp block itself stays.
                for dy in 1..=HEADROOM + 1 {
                    c.place(x, y + dy, z, self.air, Layer::Cut);
                }
            }
        }
    }

    /// The level of a path's ground at column `(x, z)`: the top ground below a ramp block.
    fn level(&self, c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<i32> {
        let (y, _) = ground(c, x, z)?;
        let ramp = c.get(x, y, z) == Some(self.firm)
            && c.get(x, y - 1, z)
                .is_some_and(|b| self.tread.iter().any(|t| t.1 == b));
        Some(if ramp { y - 1 } else { y })
    }

    /// Whether a column `e` blocks beyond a path's edge is part of its tread: the edge frays.
    fn on_tread(&self, e: f32, x: i32, z: i32) -> bool {
        e <= 0.0 || (e <= FRAY && hash::unit(hash::at2(self.seed ^ 0xf7a, x, z)) < FRAY_SHARE)
    }

    /// The tread block of column `(x, z)`: patches of each block with ragged edges.
    fn tread_block(&self, x: i32, z: i32) -> (f64, BlockId, bool) {
        let patch = gradient2(
            self.seed ^ 0x7ead,
            f64::from(x) / TREAD_PATCH,
            f64::from(z) / TREAD_PATCH,
        );
        let jitter = hash::unit(hash::at2(self.seed ^ 0x7eb, x, z)) - 0.5;
        let v = (0.5 + 0.8 * patch + 0.3 * jitter).clamp(0.0, 0.999);
        self.tread
            .iter()
            .find(|t| v < t.0)
            .or(self.tread.last())
            .copied()
            .unwrap_or((1.0, self.firm, false))
    }

    /// A fern or bush on the ground at `(x, y, z)`, picked by `h`.
    fn plant(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], h: u64) {
        let free = match c.spot(x, y + 1, z) {
            Spot::Air => true,
            Spot::Plant => c.spot(x, y + 2, z) != Spot::Plant,
            _ => false,
        };
        let pick = usize::try_from(mix64(h) % 3).unwrap_or(0);
        if free && let Some(&plant) = self.plants.get(pick) {
            c.place(x, y + 1, z, plant, Layer::Decor);
        }
    }
}

/// The levels of the columns of an area ([`Paths::level`]), read once each.
struct Levels {
    x0: i32,
    z0: i32,
    /// Per column: its level, [`Levels::UNREAD`] or [`Levels::NONE`].
    y: [i32; COLUMNS],
}

impl Levels {
    const UNREAD: i32 = i32::MIN;
    const NONE: i32 = i32::MIN + 1;

    fn new(x0: i32, z0: i32) -> Self {
        Self {
            x0,
            z0,
            y: [Self::UNREAD; COLUMNS],
        }
    }

    /// The level of column `(x, z)`, `None` without ground or outside the area.
    fn get(&mut self, paths: &Paths, c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<i32> {
        let (dx, dz) = (x - self.x0, z - self.z0);
        if !(0..AREA).contains(&dx) || !(0..AREA).contains(&dz) {
            return None;
        }
        let slot = self.y.get_mut(usize::try_from(dz * AREA + dx).ok()?)?;
        if *slot == Self::UNREAD {
            *slot = paths.level(c, x, z).unwrap_or(Self::NONE);
        }
        (*slot != Self::NONE).then_some(*slot)
    }

    /// Whether column `(x, z)` at level `y` is the edge of a cliff: a neighbour lies at least
    /// [`CLIFF`] blocks higher or lower.
    fn steep(&mut self, paths: &Paths, c: &Canvas<'_, '_>, x: i32, z: i32, y: i32) -> bool {
        SIDES.iter().any(|&(dx, dz)| {
            self.get(paths, c, x + dx, z + dz)
                .is_some_and(|n| (n - y).abs() >= CLIFF)
        })
    }
}

/// The top ground of column `(x, z)` with its spot, passing air, plants and trees: the open
/// sky in steps of 16 blocks, then the trees in steps of 4 (a layer of other blocks thinner
/// than that among them is missed).
fn ground(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 16 > min_y && c.spot(x, y - 16, z) == Spot::Air && c.spot(x, y - 8, z) == Spot::Air {
        y -= 16;
    }
    while y - 4 > min_y && c.spot(x, y - 4, z).is_open() {
        y -= 4;
    }
    c.ground(x, z, y, min_y)
}

/// One link of the network: a meandering curve between two junctions.
#[derive(Debug, Clone, Copy, Default)]
struct Link {
    from: [f64; 2],
    /// Along the link from `from` to its other junction, and across it (to the left).
    along: [f64; 2],
    across: [f64; 2],
    length: f64,
    /// Sizes of its two swings (`± meander × length`) and of its wiggle.
    swing: [f64; 2],
    phase: [f64; 2],
    /// Half the width of its tread, before it changes along the way.
    half_width: f64,
    pieces: usize,
    /// Its bounds with the widest tread: `x0, z0, x1, z1`.
    bounds: [f64; 4],
}

impl Link {
    fn new(a: [f64; 2], b: [f64; 2], h: u64, (half_width, meander): (f64, f64)) -> Self {
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = along[0].hypot(along[1]).max(1.0);
        let draw = |salt: u64| hash::unit(mix64(h ^ salt));
        let swing = [
            meander * length * (2.0 * draw(0xa1) - 1.0),
            0.5 * meander * length * (2.0 * draw(0xa2) - 1.0),
        ];
        let half_width = half_width * (0.8 + 0.4 * draw(0x3d));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few pieces"
        )]
        let pieces = ((length / PIECE).ceil() as usize).clamp(2, MAX_PIECES);
        let reach = swing[0].abs() + swing[1].abs() + WIGGLE + half_width * 1.25;
        Self {
            from: a,
            along: [along[0] / length, along[1] / length],
            across: [-along[1] / length, along[0] / length],
            length,
            swing,
            phase: [draw(0xb1) * TAU, draw(0xb2) * TAU],
            half_width,
            pieces,
            bounds: [
                a[0].min(b[0]) - reach,
                a[1].min(b[1]) - reach,
                a[0].max(b[0]) + reach,
                a[1].max(b[1]) + reach,
            ],
        }
    }

    /// Point `k` of its pieces with the half width of the tread there: `[x, z, half width]`.
    fn point(&self, k: usize) -> [f64; 3] {
        #[expect(clippy::cast_precision_loss, reason = "a few pieces")]
        let t = k as f64 / self.pieces as f64;
        let d = t * self.length;
        let envelope = (PI * t).sin();
        let side = self.swing[0] * envelope
            + self.swing[1] * (TAU * t).sin()
            + WIGGLE * envelope * (TAU * d / WIGGLE_WAVE + self.phase[0]).sin();
        let half = self.half_width * (1.0 + 0.25 * (TAU * d / WIDTH_WAVE + self.phase[1]).sin());
        [
            self.from[0] + self.along[0] * d + self.across[0] * side,
            self.from[1] + self.along[1] * d + self.across[1] * side,
            half,
        ]
    }
}

/// How far `(x, z)` lies beyond the edge of the tread along the piece from `p` to `q`, if not
/// beyond `reach` blocks from its middle line.
fn piece_edge(p: [f32; 3], q: [f32; 3], (x, z): (f32, f32), reach: f32) -> Option<f32> {
    let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
    let len2 = (dx * dx + dz * dz).max(1e-6);
    let t = (((x - p[0]) * dx + (z - p[1]) * dz) / len2).clamp(0.0, 1.0);
    let (ox, oz) = (x - p[0] - t * dx, z - p[1] - t * dz);
    let d2 = ox * ox + oz * oz;
    (d2 <= reach * reach).then(|| d2.sqrt() - (p[2] + t * (q[2] - p[2])))
}

/// The centre of column `(x, z)`.
#[expect(
    clippy::cast_precision_loss,
    reason = "block coordinates stay far below 2^24"
)]
fn column_centre(x: i32, z: i32) -> (f32, f32) {
    (x as f32 + 0.5, z as f32 + 0.5)
}

/// A coordinate or width as stored with the pieces.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates and widths"
)]
fn to_f32(v: f64) -> f32 {
    v as f32
}

/// The paths of one populate area: the links reaching it and the distance field of their
/// edges over its columns.
#[derive(Debug)]
pub(super) struct Lanes {
    x0: i32,
    z0: i32,
    /// How far beyond the edge of a path the links reaching the area may be measured, in
    /// blocks.
    reach: f32,
    /// The points of the links' pieces (`x, z, half width`), link after link.
    points: [[f32; 3]; MAX_POINTS],
    used: usize,
    /// Per link: its bounds with the widest tread and its first and last point.
    links: [([f32; 4], usize, usize); MAX_LINKS],
    count: usize,
    /// Per column (row by row): how far it lies beyond the edge of the nearest path, exact up
    /// to [`FIELD_MARGIN`], else [`FAR`].
    edge: [f32; COLUMNS],
    /// Per biome cell (row by row): whether its biome has paths and it lies off the building
    /// ground of structures.
    open: [bool; (CELLS * CELLS) as usize],
}

impl Lanes {
    /// Adds `link` if it comes within [`Lanes::reach`] of the area and there is room for it.
    fn add(&mut self, link: &Link) {
        let margin = f64::from(self.reach);
        let area = [
            f64::from(self.x0) - margin,
            f64::from(self.z0) - margin,
            f64::from(self.x0 + AREA) + margin,
            f64::from(self.z0 + AREA) + margin,
        ];
        let b = link.bounds;
        let reaches = b[0] <= area[2] && b[2] >= area[0] && b[1] <= area[3] && b[3] >= area[1];
        let end = self.used + link.pieces + 1;
        if !reaches || end > MAX_POINTS || self.count >= MAX_LINKS {
            return;
        }
        for (k, slot) in self
            .points
            .iter_mut()
            .skip(self.used)
            .take(link.pieces + 1)
            .enumerate()
        {
            *slot = link.point(k).map(to_f32);
        }
        if let Some(slot) = self.links.get_mut(self.count) {
            *slot = (b.map(to_f32), self.used, end);
        }
        self.used = end;
        self.count += 1;
    }

    /// The pieces of the links, as pairs of points, with the bounds of their link.
    fn pieces(&self) -> impl Iterator<Item = ([f32; 4], [f32; 3], [f32; 3])> + '_ {
        self.links
            .iter()
            .take(self.count)
            .flat_map(|&(bounds, a, b)| {
                let points = self.points.get(a..b).unwrap_or(&[]);
                points.windows(2).filter_map(move |w| match *w {
                    [p, q] => Some((bounds, p, q)),
                    _ => None,
                })
            })
    }

    /// Draws the links' edges into the distance field.
    fn draw(&mut self) {
        let (x0, z0) = (self.x0, self.z0);
        let mut edge = [FAR; COLUMNS];
        for (_, p, q) in self.pieces() {
            let reach = p[2].max(q[2]) + FIELD_MARGIN;
            #[expect(clippy::cast_possible_truncation, reason = "block coordinates")]
            let (bx0, bz0, bx1, bz1) = (
                ((p[0].min(q[0]) - reach).floor() as i32).max(x0),
                ((p[1].min(q[1]) - reach).floor() as i32).max(z0),
                ((p[0].max(q[0]) + reach).ceil() as i32).min(x0 + AREA - 1),
                ((p[1].max(q[1]) + reach).ceil() as i32).min(z0 + AREA - 1),
            );
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let Some(e) = piece_edge(p, q, column_centre(x, z), reach) else {
                        continue;
                    };
                    if let Some(slot) = usize::try_from((z - z0) * AREA + x - x0)
                        .ok()
                        .and_then(|i| edge.get_mut(i))
                        && e < *slot
                    {
                        *slot = e;
                    }
                }
            }
        }
        for e in &mut edge {
            if *e > FIELD_MARGIN {
                *e = FAR;
            }
        }
        self.edge = edge;
    }

    /// Closes the biome cells on the building ground of structures.
    fn keep_off_sites(&mut self, model: Option<&dyn WorldModel>) {
        let Some(model) = model else {
            return;
        };
        let mut positions = [[0, 0]; (CELLS * CELLS) as usize];
        let mut cells = [0_usize; (CELLS * CELLS) as usize];
        let mut n = 0;
        for (i, &open) in self.open.iter().enumerate() {
            let near = (0..CELL * CELL).any(|k| {
                let ci = i32::try_from(i).unwrap_or(0);
                let x = self.x0 + ci % CELLS * CELL + k % CELL;
                let z = self.z0 + ci / CELLS * CELL + k / CELL;
                self.field(x, z) < FAR
            });
            if open
                && near
                && let (Some(p), Some(c)) = (positions.get_mut(n), cells.get_mut(n))
            {
                let ci = i32::try_from(i).unwrap_or(0);
                *p = [
                    self.x0 + ci % CELLS * CELL + CELL / 2,
                    self.z0 + ci / CELLS * CELL + CELL / 2,
                ];
                *c = i;
                n += 1;
            }
        }
        if n == 0 {
            return;
        }
        let mut out = [ColumnSample::default(); (CELLS * CELLS) as usize];
        let (Some(at), Some(samples)) = (positions.get(..n), out.get_mut(..n)) else {
            return;
        };
        model.sample(at, FieldSet::of(&[Field::Site]), samples);
        for (sample, &cell) in samples.iter().zip(&cells) {
            if sample.site > 0.0
                && let Some(open) = self.open.get_mut(cell)
            {
                *open = false;
            }
        }
    }

    /// The index of column `(x, z)` in the area, if inside.
    fn column(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = (x - self.x0, z - self.z0);
        ((0..AREA).contains(&dx) && (0..AREA).contains(&dz))
            .then(|| usize::try_from(dz * AREA + dx).ok())
            .flatten()
    }

    /// Whether the biome cell of `(x, z)` has paths and undergrowth.
    fn open_at(&self, x: i32, z: i32) -> bool {
        let (dx, dz) = (x - self.x0, z - self.z0);
        ((0..AREA).contains(&dx) && (0..AREA).contains(&dz))
            && usize::try_from(dz / CELL * CELLS + dx / CELL)
                .ok()
                .and_then(|i| self.open.get(i))
                .copied()
                .unwrap_or(false)
    }

    /// The distance field at `(x, z)`, ignoring the biome cells.
    fn field(&self, x: i32, z: i32) -> f32 {
        self.column(x, z)
            .and_then(|i| self.edge.get(i))
            .copied()
            .unwrap_or(FAR)
    }

    /// Whether `(x, z)` lies within `margin` blocks of a path (at most [`Lanes::reach`]).
    pub(super) fn near(&self, x: i32, z: i32, margin: f32) -> bool {
        if !self.open_at(x, z) {
            return false;
        }
        if margin <= FIELD_MARGIN {
            return self.field(x, z) <= margin;
        }
        let (px, pz) = column_centre(x, z);
        let inside = |b: [f32; 4], m: f32| {
            px >= b[0] - m && px <= b[2] + m && pz >= b[1] - m && pz <= b[3] + m
        };
        self.pieces().any(|(bounds, p, q)| {
            let reach = p[2].max(q[2]) + margin;
            inside(bounds, margin)
                && inside(
                    [
                        p[0].min(q[0]),
                        p[1].min(q[1]),
                        p[0].max(q[0]),
                        p[1].max(q[1]),
                    ],
                    reach,
                )
                && piece_edge(p, q, (px, pz), reach).is_some_and(|e| e <= margin)
        })
    }
}

impl tree::Lanes for Lanes {
    fn edge(&self, x: i32, z: i32) -> f32 {
        if self.open_at(x, z) {
            self.field(x, z)
        } else {
            FAR
        }
    }
}
