//! The sculpted wonders (`docs/design/fantasy-nature.md`, T1–T4): floating islands, giant
//! arches, sea stacks and arches, overhanging shelves on cliffs, as sculpts of the terrain density
//! ([`soulgen_core::sculpt`]).
//!
//! A sculpt finds its sculptures by tiles of [`TILE`] blocks, cached: the terrain asks for
//! every lattice cell, and a tile without any costs one cache lookup. A tile's sculptures come
//! from the wonders reaching into it ([`Siting`]), each wonder's built once and cached, or, for
//! the overhangs, from their own grid. Every sculpture is a pure function of the seed and the
//! model, so chunks meet without seams.

mod arches;
mod falls;
mod islands;
mod overhangs;
mod shapes;
mod stacks;

use std::fmt;
use std::sync::Arc;

use soulgen_core::cache::Cache;
use soulgen_core::field::WorldModel;
use soulgen_core::role::Bounds;
use soulgen_core::sculpt::{Sculpt, Sculpts, Sculpture};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::hash::{self, mix64};

pub(crate) use falls::{FallCaves, IslandFalls};
pub use overhangs::OverhangOptions;

use super::{Siting, Wonder, WondersConfig};

/// Blocks per side of the tiles sculptures are looked up by: a whole number of chunks, so a
/// chunk's density batch asks one tile.
const TILE: i32 = 64;
/// Tiles a sculpt keeps: those around a few generation fronts. Most hold no sculpture (no
/// allocation), so an entry costs about 100 bytes.
const TILES: usize = 512;
/// Wonders whose sculptures a sculpt keeps.
const WONDERS: usize = 64;
/// How far a wonder's sculptures may reach beyond its footprint, in blocks.
const BEYOND: i32 = 32;

/// One family of sculpted shapes: the sculptures of a tile and the shape of each.
pub(super) trait Shapes: Send + Sync + fmt::Debug {
    /// The family's name in maps.
    fn name(&self) -> &'static str;

    /// Adds every sculpture whose columns overlap the blocks `x0..=x1` by `z0..=z1` to `out`.
    fn tile(&self, area: [i32; 4], model: &dyn WorldModel, out: &mut Vec<Sculpture>);

    /// The depth of `sculpture` at `pos` ([`Sculpt::shape`]).
    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32;
}

/// A family of shapes as a sculpt: its sculptures looked up by cached tiles.
pub(super) struct Tiled<S> {
    shapes: S,
    tiles: Cache<(i32, i32), Vec<Sculpture>>,
}

impl<S: Shapes> Tiled<S> {
    fn new(shapes: S) -> Self {
        Self {
            shapes,
            tiles: Cache::new(TILES),
        }
    }
}

impl<S> fmt::Debug for Tiled<S>
where
    S: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tiled")
            .field("shapes", &self.shapes)
            .finish_non_exhaustive()
    }
}

impl<S: Shapes> Sculpt for Tiled<S> {
    fn name(&self) -> &str {
        self.shapes.name()
    }

    fn sculptures(&self, area: Bounds, model: &dyn WorldModel, found: &mut dyn FnMut(Sculpture)) {
        let tile = |v: f64| block(v).div_euclid(TILE);
        for tz in tile(area.z0)..=tile(area.z1) {
            for tx in tile(area.x0)..=tile(area.x1) {
                let sculptures = self.tiles.get_or_compute((tx, tz), || {
                    let (x0, z0) = (tx * TILE, tz * TILE);
                    let mut out = Vec::new();
                    self.shapes
                        .tile([x0, z0, x0 + TILE - 1, z0 + TILE - 1], model, &mut out);
                    out
                });
                for s in sculptures.iter() {
                    // A sculpture across tiles is found in each: once, in the first tile of the
                    // area it overlaps.
                    let columns = s.bounds.columns();
                    let first = (tile(columns.x0.max(area.x0)), tile(columns.z0.max(area.z0)));
                    if columns.overlaps(&area) && first == (tx, tz) {
                        found(*s);
                    }
                }
            }
        }
    }

    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32 {
        self.shapes.shape(sculpture, pos)
    }
}

/// The wonders of some kinds and their sculptures, built once per wonder.
#[derive(Debug)]
pub(super) struct Built {
    siting: Arc<Siting>,
    kinds: Vec<u16>,
    wonders: Cache<(u16, i32, i32), Vec<Sculpture>>,
}

impl Built {
    /// The enabled ones of the kinds `names`; `None` if none is.
    fn new(siting: &Arc<Siting>, names: &[&str]) -> Option<Self> {
        let kinds: Vec<u16> = names.iter().filter_map(|n| siting.enabled(n)).collect();
        (!kinds.is_empty()).then(|| Self {
            siting: Arc::clone(siting),
            kinds,
            wonders: Cache::new(WONDERS),
        })
    }

    /// Adds the sculptures of the wonders reaching into `area` overlapping it to `out`, each
    /// wonder's made by `build` the first time.
    fn tile(
        &self,
        area: [i32; 4],
        model: &dyn WorldModel,
        out: &mut Vec<Sculpture>,
        build: impl Fn(&Wonder, &dyn WorldModel, &mut Vec<Sculpture>),
    ) {
        let [x0, z0, x1, z1] = area;
        let wide = [x0 - BEYOND, z0 - BEYOND, x1 + BEYOND, z1 + BEYOND];
        let bounds = Bounds {
            x0: f64::from(x0),
            z0: f64::from(z0),
            x1: f64::from(x1) + 1.0,
            z1: f64::from(z1) + 1.0,
        };
        self.siting.each(model, wide, |w| {
            if !self.kinds.contains(&w.kind) {
                return;
            }
            let sculptures = self.wonders.get_or_compute((w.kind, w.x, w.z), || {
                let mut built = Vec::new();
                build(w, model, &mut built);
                built
            });
            out.extend(
                sculptures
                    .iter()
                    .filter(|s| s.bounds.columns().overlaps(&bounds)),
            );
        });
    }
}

/// The sculpts of the wonders of `siting` and of `config`'s overhangs, drawn from `seed`.
pub(crate) fn sculpts(siting: &Arc<Siting>, config: &WondersConfig, seed: WorldSeed) -> Sculpts {
    let mut out: Vec<Box<dyn Sculpt>> = Vec::new();
    if let Some(islands) = islands::Islands::new(siting) {
        out.push(Box::new(Tiled::new(islands)));
    }
    if let Some(arches) = arches::Arches::new(siting) {
        out.push(Box::new(Tiled::new(arches)));
    }
    if let Some(stacks) = stacks::Stacks::new(siting) {
        out.push(Box::new(Tiled::new(stacks)));
    }
    if let Some(overhangs) =
        overhangs::Overhangs::new(&config.overhangs, seed.derive("wonders.overhangs"))
    {
        out.push(Box::new(Tiled::new(overhangs)));
    }
    Sculpts::new(out)
}

/// A random number in `0..1` from `seed` and `salt`.
fn unit(seed: u64, salt: u64) -> f32 {
    crate::to_f32(hash::unit(mix64(seed ^ salt)))
}

/// A random number in `low..high` from `seed` and `salt`.
fn between(seed: u64, salt: u64, low: f32, high: f32) -> f32 {
    low + (high - low) * unit(seed, salt)
}

/// A phase for the bumps of a shape, from its sculpture's seed.
fn phase(seed: u64) -> f32 {
    100.0 * unit(seed, 0xf00d)
}

/// The block holding coordinate `v`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates of the world, far inside i32"
)]
fn block(v: f64) -> i32 {
    v.floor() as i32
}

/// The block holding coordinate `v`.
fn block_f32(v: f32) -> i32 {
    block(f64::from(v))
}

/// A small count or index as a coordinate factor.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of samples and directions, far below 2^24"
)]
fn small(v: usize) -> f32 {
    v as f32
}

/// The whole part of a small non-negative draw (a count).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "draws of a few dozen at most, clamped to be non-negative"
)]
fn whole(v: f32) -> u64 {
    v.max(0.0) as u64
}
