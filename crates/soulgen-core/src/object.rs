//! Large objects: shapes of blocks wider than the populate step reaches, such as giant trees,
//! mushroom forests, crystal fields and basalt coasts (`docs/design/fantasy-nature.md`,
//! section 2, "Large objects across chunks").
//!
//! The populate step of a chunk may change the blocks of its neighbours, about 16 blocks beyond
//! it; a larger object would be cut off. So every chunk draws every object that overlaps it, on
//! a canvas clipped to its own columns ([`Canvas::clipped`]): each block of an object is
//! written by the populate step of its own chunk only. An object is a pure function of the
//! world's seed and model: where it stands and how it is shaped come from them, its ground from
//! the model ([`Ground`]), never from blocks beyond the chunk. So the chunks of an object meet
//! without seams, whichever chunk is populated first and on whichever thread.
//!
//! Costs: a chunk no object reaches pays one query per kind ([`LargeObject::objects`]); a chunk
//! an object reaches samples the model at 25 columns ([`Ground`]) and draws the objects' part
//! in it. Memory: per thread the objects of one chunk and its ground.

use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use crate::chunk::ChunkData;
use crate::field::{ColumnSample, Field, FieldSet, WorldModel};
use crate::hook::{Hook, Step};
use crate::tree::{Canvas, Kinds};

/// A box of blocks: `min..=max` per axis (X, Y, Z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Extent {
    /// Lowest X, Y and Z.
    pub min: [i32; 3],
    /// Highest X, Y and Z.
    pub max: [i32; 3],
}

impl Extent {
    /// The columns it covers: `x0, z0, x1, z1`, inclusive.
    pub const fn columns(&self) -> [i32; 4] {
        [self.min[0], self.min[2], self.max[0], self.max[2]]
    }

    /// Whether it covers any of the columns `x0..=x1` by `z0..=z1`.
    pub const fn overlaps(&self, [x0, z0, x1, z1]: [i32; 4]) -> bool {
        self.min[0] <= x1 && x0 <= self.max[0] && self.min[2] <= z1 && z0 <= self.max[2]
    }

    /// The columns it shares with `x0..=x1` by `z0..=z1`, if any: where a drawing needs to
    /// look on a clipped canvas ([`Canvas::clip`]).
    pub fn within(&self, [x0, z0, x1, z1]: [i32; 4]) -> Option<[i32; 4]> {
        let c = [
            self.min[0].max(x0),
            self.min[2].max(z0),
            self.max[0].min(x1),
            self.max[2].min(z1),
        ];
        (c[0] <= c[2] && c[1] <= c[3]).then_some(c)
    }
}

/// The parameters an object carries for its kind ([`Object::params`]).
pub const OBJECT_PARAMS: usize = 8;

/// One object a kind placed: plain values, so finding objects allocates nothing. What the
/// parameters mean is the kind's own business (its size, the height of its anchor, ...).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Object {
    /// A box holding every block it places: it places nothing outside.
    pub extent: Extent,
    /// The object's own randomness.
    pub seed: u64,
    /// Size, orientation, anchor height and whatever else the object's shape needs.
    pub params: [f32; OBJECT_PARAMS],
}

/// One kind of large object (giant trees, crystal fields, ...): where its objects stand and how
/// they are drawn. Objects are a pure function of the world's seed and model.
pub trait LargeObject: Send + Sync + fmt::Debug {
    /// The kind's name in maps and the configuration (`giant_trees`).
    fn name(&self) -> &str;

    /// Calls `found` with each of its objects whose extent overlaps the columns `x0..=x1` by
    /// `z0..=z1`, in a fixed order. Called once per populated chunk: finding none must be cheap
    /// (a test of the few cells of whatever grid places them). Everything that decides an
    /// object's shape is decided here or in [`LargeObject::draw`] from the seed and the model
    /// (the ground at its anchor: [`WorldModel::column`]), so every chunk finds the same object.
    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object));

    /// Draws `object` on `canvas` through [`Canvas::place`]: the canvas is clipped to the
    /// columns of one chunk and drops the rest, so a drawing looks only at the columns its
    /// object shares with the clip ([`Extent::within`]). Whatever it reads from the canvas or
    /// `ground` may only decide the blocks of the column it was read in: the shape itself comes
    /// from the object, else the parts drawn by different chunks would not meet.
    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>);
}

/// The fields of the model each column of [`Ground`] holds.
pub const GROUND_FIELDS: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel]);

/// Blocks between the columns [`Ground`] samples the model at, as a shift: the terrain samples
/// the model every 4 blocks (the width of the host's interpolation cells) and interpolates
/// between, so the ground interpolated the same way is where the terrain has it.
const LATTICE_SHIFT: i32 = 2;

/// The ground of the columns a canvas draws in, as the world model and the terrain have it:
/// the height and water level ([`GROUND_FIELDS`]) sampled every 4 blocks and interpolated
/// between, as the terrain does. A chunk samples 25 columns.
#[derive(Debug, Clone, Copy)]
pub struct Ground<'a> {
    /// The columns: `x0, z0, x1, z1`, inclusive.
    area: [i32; 4],
    /// The lattice point of the first sample, in lattice units.
    origin: [i32; 2],
    /// Samples per row.
    row: usize,
    /// The samples, row by row (Z) from the lowest corner.
    points: &'a [ColumnSample],
}

impl Ground<'_> {
    /// The columns it holds: `x0, z0, x1, z1`, inclusive.
    pub const fn area(&self) -> [i32; 4] {
        self.area
    }

    /// The ground height at `(x, z)` (Y of the top of the ground, fractional), `None`
    /// outside its area.
    #[inline]
    pub fn height(&self, x: i32, z: i32) -> Option<f32> {
        self.interpolate(x, z, |c| c.height)
    }

    /// The water level at `(x, z)` (see [`Field::WaterLevel`]), `None` outside its area.
    #[inline]
    pub fn water_level(&self, x: i32, z: i32) -> Option<f32> {
        self.interpolate(x, z, |c| c.water_level)
    }

    /// `field` at `(x, z)`, between the four lattice points around it.
    fn interpolate(&self, x: i32, z: i32, field: impl Fn(&ColumnSample) -> f32) -> Option<f32> {
        let [x0, z0, x1, z1] = self.area;
        if x < x0 || z < z0 || x > x1 || z > z1 {
            return None;
        }
        let (i, j) = (x >> LATTICE_SHIFT, z >> LATTICE_SHIFT);
        let at = |di: i32, dj: i32| {
            let (pi, pj) = (i + di - self.origin[0], j + dj - self.origin[1]);
            let index = usize::try_from(pj).ok()? * self.row + usize::try_from(pi).ok()?;
            self.points.get(index).map(&field)
        };
        Some(bilinear(
            [at(0, 0)?, at(1, 0)?, at(0, 1)?, at(1, 1)?],
            x - (i << LATTICE_SHIFT),
            z - (j << LATTICE_SHIFT),
        ))
    }
}

/// The ground height at `(x, z)` as the terrain builds it (Y of the top of the ground,
/// fractional): the model's height at the four lattice points around the column, interpolated
/// as [`Ground::height`]. Samples the model at 4 columns.
pub fn ground_height(model: &dyn WorldModel, x: i32, z: i32) -> f32 {
    let (i, j) = (x >> LATTICE_SHIFT, z >> LATTICE_SHIFT);
    let at =
        [[i, j], [i + 1, j], [i, j + 1], [i + 1, j + 1]].map(|p| p.map(|v| v << LATTICE_SHIFT));
    let mut corners = [ColumnSample::default(); 4];
    model.sample(&at, FieldSet::of(&[Field::Height]), &mut corners);
    bilinear(
        corners.map(|c| c.height),
        x - (i << LATTICE_SHIFT),
        z - (j << LATTICE_SHIFT),
    )
}

/// The top block of the ground at `(x, z)` as the terrain builds it ([`ground_height`]): the
/// terrain is solid where it lies below the height.
#[expect(clippy::cast_possible_truncation, reason = "a block height")]
pub fn top_block(model: &dyn WorldModel, x: i32, z: i32) -> i32 {
    ground_height(model, x, z).ceil() as i32 - 1
}

/// The value at `(dx, dz)` (blocks from the lattice point of `v[0]` within its cell) between
/// the lattice values `v`: `(0, 0)`, `(1, 0)`, `(0, 1)`, `(1, 1)`.
fn bilinear([v00, v10, v01, v11]: [f32; 4], dx: i32, dz: i32) -> f32 {
    let step = f32::from(1_u8 << LATTICE_SHIFT);
    let (fx, fz) = (fraction(dx) / step, fraction(dz) / step);
    let top = v00 * (1.0 - fx) + v10 * fx;
    let bottom = v01 * (1.0 - fx) + v11 * fx;
    top * (1.0 - fz) + bottom * fz
}

/// A block offset within a lattice cell as a value.
fn fraction(d: i32) -> f32 {
    f32::from(u8::try_from(d).unwrap_or(0))
}

/// The large objects of a world as a populate hook: each chunk draws the parts of the objects
/// overlapping it.
#[derive(Debug)]
pub struct Objects {
    kinds: Vec<Box<dyn LargeObject>>,
    spots: Kinds,
    model: Arc<dyn WorldModel>,
}

impl Objects {
    /// The hook drawing the objects of `kinds`, in this order, with the block spots `spots`
    /// (which blocks objects may replace: [`Canvas::place`]) on the ground of `model`.
    pub fn new(kinds: Vec<Box<dyn LargeObject>>, spots: Kinds, model: Arc<dyn WorldModel>) -> Self {
        Self {
            kinds,
            spots,
            model,
        }
    }

    /// Whether the world has no kinds of large objects.
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    /// The name of kind `index` (`None` past the last).
    pub fn name(&self, index: usize) -> Option<&str> {
        self.kinds.get(index).map(|k| k.name())
    }

    /// Draws every object overlapping the clip of `canvas` ([`Canvas::clip`]), kind by kind.
    /// The populate hook clips to its chunk; tools may draw a larger area at once, with the
    /// same blocks.
    pub fn draw(&self, canvas: &mut Canvas<'_, '_>) {
        let area = canvas.clip();
        with_buffers(|b| {
            b.found.clear();
            for (index, kind) in self.kinds.iter().enumerate() {
                kind.objects(area, self.model.as_ref(), &mut |object| {
                    if object.extent.overlaps(area) {
                        b.found.push((index, object));
                    }
                });
            }
            if b.found.is_empty() {
                return;
            }
            let [x0, z0, x1, z1] = area.map(|v| v >> LATTICE_SHIFT);
            b.positions.clear();
            b.positions.extend(
                (z0..=z1 + 1)
                    .flat_map(|j| (x0..=x1 + 1).map(move |i| [i, j].map(|v| v << LATTICE_SHIFT))),
            );
            b.ground.clear();
            b.ground.resize(b.positions.len(), ColumnSample::default());
            self.model
                .sample(&b.positions, GROUND_FIELDS, &mut b.ground);
            let ground = Ground {
                area,
                origin: [x0, z0],
                row: usize::try_from(x1 - x0 + 2).unwrap_or(0),
                points: &b.ground,
            };
            for (index, object) in &b.found {
                if let Some(kind) = self.kinds.get(*index) {
                    kind.draw(object, &ground, canvas);
                }
            }
        });
    }
}

impl Hook for Objects {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let mut canvas = Canvas::new(chunk, &self.spots).clipped([x0, z0, x0 + 15, z0 + 15]);
        self.draw(&mut canvas);
    }
}

/// A thread's buffers for [`Objects::draw`], kept for the life of the thread: the objects of a
/// chunk and its ground (about 1 KiB).
#[derive(Debug, Default)]
struct Buffers {
    found: Vec<(usize, Object)>,
    positions: Vec<[i32; 2]>,
    ground: Vec<ColumnSample>,
}

thread_local! {
    static BUFFERS: RefCell<Buffers> = RefCell::default();
}

/// Runs `f` with this thread's buffers; a nested call (an object drawing objects) gets fresh
/// ones.
fn with_buffers<R>(f: impl FnOnce(&mut Buffers) -> R) -> R {
    if BUFFERS
        .try_with(|b| b.try_borrow_mut().is_ok())
        .unwrap_or(false)
    {
        BUFFERS.with_borrow_mut(f)
    } else {
        f(&mut Buffers::default())
    }
}

#[cfg(test)]
mod tests;
