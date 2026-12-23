//! Where trees stand: the populate hook.
//!
//! The chunk is divided into 4×4-block cells, each holding at most one tree at a point jittered
//! inside it, so trees keep a natural spacing without a global view. A cell's tree grows if
//!
//! 1. the cell is not next to a giant site (giants stand in a small clearing),
//! 2. the ground at its point is soil (or water over soil for species standing in water) with
//!    room above, not steeper than the limit,
//! 3. a draw against the summed densities of the species in the biome there (the surface biome
//!    and the cave biomes 12 and 28 blocks below) succeeds; the species is then drawn by its
//!    share of that density.
//!
//! All draws come from hashes of the world's tree seed and the cell, so a cell decides the same
//! whenever its chunk is populated. Trees are grown into the 3×3 chunks around their chunk:
//! they reach up to 16 blocks beyond its border.

use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::hook::{Hook, Step};
use std::sync::Arc;

use soulgen_core::tree::{Canvas, Clearings, Disc, Form, Kinds, Spot, Tree, TreeSpecies};
use soulgen_noise::hash::{self, mix64};

use super::Member;
use super::paths::{Lanes, Paths};
use super::variety::{Look, Variety};

/// Blocks per cell side, and cells per chunk side.
const CELL: i32 = 4;
const CELLS: i32 = 16 / CELL;
/// Cells per chunk: the most trees a chunk can hold.
const CELLS_PER_CHUNK: f64 = 16.0;
/// Deepest water a scan passes before it gives up on the column.
const MAX_WATER: u8 = 8;
/// Depths below the ground at which cave biomes count for the ground above.
const CAVE_DEPTHS: [i32; 2] = [12, 28];
/// How far trunks keep from a clearing: wide trunks, buttresses, prop roots and the slope
/// check stay out of it.
const CLEARING_MARGIN: i32 = 6;
/// The most clearings an area holds: the cells of rock features and the chunks of rock gardens
/// reaching it.
const MAX_CLEARINGS: usize = 48;

/// The trees of a world: its species and where they grow.
#[derive(Debug)]
pub(super) struct Trees {
    kinds: Kinds,
    members: Vec<Member>,
    /// Trees per chunk of each member by biome id: `density[biome * members + member]`.
    density: Vec<f64>,
    seed: u64,
    giants: f64,
    max_slope: i32,
    /// Ground kept free for rock features, if any.
    clearings: Option<Arc<dyn Clearings>>,
    /// The world model, whose structure sites fallen trunks keep off.
    model: Option<Arc<dyn WorldModel>>,
    /// Clearings, groves, autumn patches, thickets and the density wave.
    variety: Variety,
    /// Paths through jungles, if any.
    paths: Option<Paths>,
}

/// What trees keep off: the clearings of rock features and, for fallen trunks, the structure
/// sites of the world model.
pub(super) type KeepOff = (Option<Arc<dyn Clearings>>, Option<Arc<dyn WorldModel>>);

/// The ground found at a tree's point.
#[derive(Debug, Clone, Copy)]
struct Ground {
    /// Y of the top ground block.
    y: i32,
    spot: Spot,
    /// Water blocks above it.
    water: u8,
}

impl Trees {
    pub(super) fn new(
        kinds: Kinds,
        members: Vec<Member>,
        seed: u64,
        (giants, max_slope): (f64, i32),
        (clearings, model): KeepOff,
        (variety, paths): (Variety, Option<Paths>),
    ) -> Self {
        let biomes = members
            .iter()
            .flat_map(|m| m.biomes.iter().map(|(b, _)| b.0 as usize + 1))
            .max()
            .unwrap_or(0);
        let mut density = vec![0.0; biomes * members.len()];
        for (i, member) in members.iter().enumerate() {
            for &(biome, trees) in &member.biomes {
                if let Some(d) = density.get_mut(biome.0 as usize * members.len() + i) {
                    *d += trees;
                }
            }
        }
        Self {
            kinds,
            members,
            density,
            seed,
            giants,
            max_slope,
            clearings,
            model,
            variety,
            paths,
        }
    }

    /// Whether the cell `(gx, gz)` is a giant site: by its own draw, unless a neighbouring
    /// giant site draws higher.
    fn giant_site(&self, gx: i32, gz: i32) -> bool {
        let own = self.site_draw(gx, gz);
        if own >= self.giants {
            return false;
        }
        neighbours(gx, gz).all(|(nx, nz)| {
            let other = self.site_draw(nx, nz);
            other >= self.giants || other > own
        })
    }

    /// Whether a neighbour of the cell is a giant site candidate (its clearing).
    fn near_giant(&self, gx: i32, gz: i32) -> bool {
        neighbours(gx, gz).any(|(nx, nz)| self.site_draw(nx, nz) < self.giants)
    }

    /// Whether `(x, z)` lies on the building ground of a structure.
    fn on_structure_site(&self, x: i32, z: i32) -> bool {
        self.model.as_ref().is_some_and(|m| {
            let mut out = [ColumnSample::default()];
            m.sample(&[[x, z]], FieldSet::of(&[Field::Site]), &mut out);
            out[0].site > 0.0
        })
    }

    fn site_draw(&self, gx: i32, gz: i32) -> f64 {
        hash::unit(mix64(hash::at2(self.seed, gx, gz) ^ 0x5157))
    }

    /// The hash of cell `(gx, gz)`, the point its tree would stand at and whether it is a giant
    /// site; `None` next to a giant site.
    fn point(&self, gx: i32, gz: i32) -> Option<(u64, [i32; 2], bool)> {
        let giant = self.giant_site(gx, gz);
        if !giant && self.near_giant(gx, gz) {
            return None;
        }
        let h = hash::at2(self.seed, gx, gz);
        let at = [gx * CELL + jitter(h), gz * CELL + jitter(h >> 8)];
        Some((h, at, giant))
    }

    /// Where trees would stand within `reach` blocks of `(x, z)` if all the ground there were
    /// fitting soil in the first of `biomes` over caves in the others, before any chunk exists.
    pub(super) fn planned(
        &self,
        (x, z): (i32, i32),
        reach: i32,
        biomes: [u32; 3],
    ) -> impl Iterator<Item = [i32; 2]> + '_ {
        let cells = move |v: i32| (v - reach).div_euclid(CELL)..=(v + reach).div_euclid(CELL);
        cells(z)
            .flat_map(move |gz| cells(x).map(move |gx| (gx, gz)))
            .filter_map(move |(gx, gz)| {
                let (h, [tx, tz], _) = self.point(gx, gz)?;
                if (tx - x).abs() > reach || (tz - z).abs() > reach {
                    return None;
                }
                let look = self.variety.look((gx, gz), (tx, tz), biomes[0], h);
                if look.cleared && !look.lone {
                    return None;
                }
                self.choose(h, biomes, &look).map(|_| [tx, tz])
            })
    }

    /// The tree of cell `(gx, gz)`, with its species, if one grows there.
    fn tree(
        &self,
        canvas: &Canvas<'_, '_>,
        lanes: Option<&Lanes>,
        gx: i32,
        gz: i32,
    ) -> Option<(Tree, &dyn TreeSpecies)> {
        let (h, [x, z], giant) = self.point(gx, gz)?;
        if canvas.cleared(x, z, CLEARING_MARGIN) {
            return None;
        }
        let ground = Self::ground(canvas, x, z)?;
        let y = ground.y + 1 + i32::from(ground.water);
        let biome = canvas.biome(x, y, z)?;
        let look = self.variety.look((gx, gz), (x, z), biome, h);
        if look.cleared && !look.lone {
            return None;
        }
        let giant = giant || look.lone;
        let caves = CAVE_DEPTHS.map(|d| canvas.biome(x, ground.y - d, z).unwrap_or(biome));
        let (member, index) = self.choose(h, [biome, caves[0], caves[1]], &look)?;
        if !member.needs.ground.contains(&ground.spot) || ground.water > member.needs.water {
            return None;
        }
        if ground.water == 0 && !self.gentle(canvas, x, z, ground.y) {
            return None;
        }
        let draw = |salt: u64| hash::unit(mix64(h ^ salt));
        let form = if giant && draw(0x61) < member.giant {
            Form::Giant
        } else if !look.lone && draw(0xfa) < member.fallen && !self.on_structure_site(x, z) {
            Form::Fallen
        } else {
            Form::Standing
        };
        let size = if giant { 1.0 } else { draw(0x5e) };
        if let (Some(paths), Some(lanes)) = (&self.paths, lanes)
            && paths.holds(biome)
            && lanes.near(x, z, paths.margin(giant || size > 0.75))
        {
            return None;
        }
        let tree = Tree {
            x,
            y,
            z,
            water: ground.water,
            seed: mix64(h ^ u64::try_from(index).unwrap_or(0)),
            #[expect(clippy::cast_possible_truncation, reason = "a unit value")]
            size: size as f32,
            form,
            biome,
        };
        let species = look
            .autumn
            .and_then(|colour| member.autumn.get(colour))
            .unwrap_or(&member.species);
        Some((tree, &**species))
    }

    /// The species drawn for a cell by the densities in `biomes` (surface first) and what the
    /// variety says, with its index; `None` if the cell stays empty.
    fn choose(&self, h: u64, biomes: [u32; 3], look: &Look) -> Option<(&Member, usize)> {
        let n = self.members.len();
        let density = |member: usize| {
            biomes
                .iter()
                .filter_map(|&b| self.density.get(b as usize * n + member))
                .fold(0.0_f64, |a, &d| a.max(d))
        };
        let total: f64 = (0..n).map(density).sum();
        let grove = look.grove.filter(|&(m, _)| m < n);
        let trees = grove.map_or(total, |(_, t)| total.max(t)) * look.density;
        let mut draw = hash::unit(mix64(h ^ 0xde75)) * CELLS_PER_CHUNK;
        if look.lone {
            // The lone tree of a clearing always grows.
            draw *= trees.min(CELLS_PER_CHUNK) / CELLS_PER_CHUNK;
        }
        if draw >= trees {
            return None;
        }
        if let Some((m, _)) = grove {
            return self.members.get(m).map(|member| (member, m));
        }
        // Denser than a tree per cell: every cell grows one, species by their shares.
        let mut pick = draw / trees.min(CELLS_PER_CHUNK) * total;
        for i in 0..n {
            pick -= density(i);
            if pick < 0.0 {
                return self.members.get(i).map(|m| (m, i));
            }
        }
        None
    }

    /// The ground at `(x, z)`: scanning down from the sky through air, plants and trees, past
    /// up to [`MAX_WATER`] blocks of water; `None` if something else comes first or the block
    /// above the ground (or water) is taken.
    fn ground(canvas: &Canvas<'_, '_>, x: i32, z: i32) -> Option<Ground> {
        let (min_y, max_y) = canvas.y_range();
        let mut y = max_y;
        // Skip the open sky in steps of 4, then scan block by block from the last air.
        while y - 4 > min_y && canvas.spot(x, y - 4, z) == Spot::Air {
            y -= 4;
        }
        let mut water = 0_u8;
        while y > min_y {
            let spot = canvas.spot(x, y, z);
            match spot {
                Spot::Water => {
                    water += 1;
                    if water > MAX_WATER {
                        return None;
                    }
                }
                s if s.is_ground() => {
                    // Other trees' blocks above count as free: the decision must not depend on
                    // which neighbour grew first.
                    let above = canvas.spot(x, y + 1 + i32::from(water), z);
                    return above.is_open().then_some(Ground { y, spot: s, water });
                }
                s if s.is_open() && water == 0 => {}
                _ => return None,
            }
            y -= 1;
        }
        None
    }

    /// Whether the ground 2 blocks around `(x, z)` lies within the slope limit of `y`.
    fn gentle(&self, canvas: &Canvas<'_, '_>, x: i32, z: i32, y: i32) -> bool {
        let limit = self.max_slope;
        [(2, 0), (-2, 0), (0, 2), (0, -2)].iter().all(|&(dx, dz)| {
            canvas
                .ground(x + dx, z + dz, y + limit + 1, y - limit - 1)
                .is_some_and(|(g, _)| (g - y).abs() <= limit)
        })
    }
}

/// The populate hook of a world's trees.
#[derive(Debug)]
pub(super) struct TreesHook(pub(super) Arc<Trees>);

impl Hook for TreesHook {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let trees = &*self.0;
        let (cx, cz) = (chunk.pos.x, chunk.pos.z);
        let mut discs = [Disc::default(); MAX_CLEARINGS];
        let n = trees.clearings.as_ref().map_or(0, |c| {
            let (x0, z0) = (cx * 16 - 16, cz * 16 - 16);
            c.discs([x0, z0, x0 + 47, z0 + 47], &mut discs)
        });
        let lanes = trees
            .paths
            .as_ref()
            .and_then(|p| p.lanes(&Canvas::new(chunk, &trees.kinds), trees.model.as_deref()));
        let mut canvas =
            Canvas::new(chunk, &trees.kinds).with_clearings(discs.get(..n).unwrap_or(&[]));
        if let Some(lanes) = &lanes {
            canvas = canvas.with_lanes(lanes);
        }
        for j in 0..CELLS {
            for i in 0..CELLS {
                let cell = (cx * CELLS + i, cz * CELLS + j);
                if let Some((tree, species)) = trees.tree(&canvas, lanes.as_ref(), cell.0, cell.1) {
                    canvas.grow_clear(|c| species.grow(&tree, c));
                }
            }
        }
        trees.variety.grow(&mut canvas, cx, cz);
        if let (Some(paths), Some(lanes)) = (&trees.paths, &lanes) {
            paths.grow(&mut canvas, lanes, cx, cz);
        }
    }
}

/// The 8 cells around `(gx, gz)`.
fn neighbours(gx: i32, gz: i32) -> impl Iterator<Item = (i32, i32)> {
    (-1..=1)
        .flat_map(move |dz| (-1..=1).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| dx != 0 || dz != 0)
        .map(move |(dx, dz)| (gx + dx, gz + dz))
}

/// A position inside a cell from the low bits of `h`.
fn jitter(h: u64) -> i32 {
    i32::try_from(h % 4).unwrap_or(0)
}
