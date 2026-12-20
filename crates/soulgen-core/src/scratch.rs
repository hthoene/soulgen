//! Per-thread working memory: the column cache of the chunk in hand and reusable buffers, so
//! density functions and hooks allocate nothing in steady state (`docs/CODE_GUIDELINES.md`,
//! "Hot paths").
//!
//! Memory per generation thread: the column cache holds at most [`COLUMN_SLOTS`] chunks of
//! [`MAX_FIELDS`] `f32` fields (64 KiB), the lattice cache [`LATTICE_SLOTS`] points of
//! [`LATTICE_FIELDS`] fields (64 KiB), the value buffer as many `f64` as the largest batch asked
//! for, the sculpture buffer as many sculptures as the most one batch reached, the cavern
//! buffer as many caverns as reached one chunk. All grow on first use and are kept for the life
//! of the thread.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use std::sync::Arc;

use crate::cave::CavernShape;
use crate::pos::ChunkPos;
use crate::sculpt::Placed;

/// Columns of a chunk.
pub const COLUMNS: usize = 16 * 16;
/// The most 2D fields (height, water level, river distance, ...) cached per column.
pub const MAX_FIELDS: usize = 16;
/// Chunks the column cache holds: the chunk in hand and the neighbours its density batches
/// reach (cell corners on the chunk's far edge belong to the next chunk).
pub const COLUMN_SLOTS: usize = 4;
/// The most 2D fields cached per lattice point.
pub const LATTICE_FIELDS: usize = 10;
/// Lattice points the lattice cache holds: a window of 32 × 32 points in which no two share a
/// slot, so every point a chunk and its neighbours read stays cached while they generate.
pub const LATTICE_SLOTS: usize = 1 << (2 * LATTICE_WINDOW_BITS);
/// Lattice points per side of the window of [`LATTICE_SLOTS`], as a power of two.
const LATTICE_WINDOW_BITS: u32 = 5;

thread_local! {
    static SCRATCH: RefCell<Scratch> = const { RefCell::new(Scratch::new()) };
}

/// Runs `f` with this thread's scratch. A nested call (or one while the thread ends) gets a
/// fresh temporary scratch instead: correct, only slower.
pub fn with_scratch<R>(f: impl FnOnce(&mut Scratch) -> R) -> R {
    // `with_borrow_mut` panics exactly in the two cases checked here.
    if SCRATCH
        .try_with(|scratch| scratch.try_borrow_mut().is_ok())
        .unwrap_or(false)
    {
        SCRATCH.with_borrow_mut(f)
    } else {
        f(&mut Scratch::new())
    }
}

/// A thread's working memory; see [`with_scratch`].
#[derive(Debug)]
pub struct Scratch {
    columns: ColumnCache,
    lattice: LatticeCache,
    values: Vec<f64>,
    placed: Vec<Placed>,
    caverns: Caverns,
}

/// The caverns reaching an area, kept for the next query of the same area.
#[derive(Debug, Default)]
pub struct Caverns {
    /// Who asked and for which area: the owner's [`ColumnOwner::id`] and the columns
    /// `[x0, z0, x1, z1]`.
    pub key: Option<(u64, [i32; 4])>,
    /// Their shapes.
    pub shapes: Vec<Arc<dyn CavernShape>>,
}

impl Scratch {
    const fn new() -> Self {
        Self {
            columns: ColumnCache::new(),
            lattice: LatticeCache::new(),
            values: Vec::new(),
            placed: Vec::new(),
            caverns: Caverns {
                key: None,
                shapes: Vec::new(),
            },
        }
    }

    /// The column cache.
    pub fn columns(&mut self) -> &mut ColumnCache {
        &mut self.columns
    }

    /// The lattice cache.
    pub fn lattice(&mut self) -> &mut LatticeCache {
        &mut self.lattice
    }

    /// The lattice cache and a buffer of sculptures, borrowed together; the buffer's contents
    /// are left over from earlier use.
    pub fn lattice_and_sculptures(&mut self) -> (&mut LatticeCache, &mut Vec<Placed>) {
        (&mut self.lattice, &mut self.placed)
    }

    /// The caverns last looked up on this thread.
    pub fn caverns(&mut self) -> &mut Caverns {
        &mut self.caverns
    }

    /// A buffer of `len` values; its contents are left over from earlier use.
    pub fn values(&mut self, len: usize) -> &mut [f64] {
        self.parts(len).1
    }

    /// The column cache and a buffer of `len` values, borrowed together.
    pub fn parts(&mut self, len: usize) -> (&mut ColumnCache, &mut [f64]) {
        if self.values.len() < len {
            self.values.resize(len, 0.0);
        }
        (&mut self.columns, &mut self.values[..len])
    }
}

/// Who owns cached columns: one per world model, so two worlds generating on the same thread
/// never see each other's columns, and a dropped world's columns are never taken for a new
/// one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnOwner(u64);

impl ColumnOwner {
    /// A new owner, different from every other in this process.
    pub fn unique() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Its number, unique in this process.
    pub fn id(self) -> u64 {
        self.0
    }
}

/// The 2D fields of a few chunks' columns: computed once per chunk, read by every density
/// batch and hook of that chunk.
#[derive(Debug)]
pub struct ColumnCache {
    slots: [ColumnSlot; COLUMN_SLOTS],
    clock: u64,
}

#[derive(Debug)]
struct ColumnSlot {
    key: Option<(ColumnOwner, ChunkPos)>,
    used: u64,
    fields: usize,
    values: Vec<f32>,
}

impl ColumnCache {
    const fn new() -> Self {
        Self {
            slots: [const { ColumnSlot::EMPTY }; COLUMN_SLOTS],
            clock: 0,
        }
    }

    /// The `fields` fields (at most [`MAX_FIELDS`]) of chunk `pos`'s columns for `owner`:
    /// cached, or made by `fill` in the least recently used slot. `fill` gets them zeroed.
    pub fn get_or_fill(
        &mut self,
        owner: ColumnOwner,
        pos: ChunkPos,
        fields: usize,
        fill: impl FnOnce(&mut ColumnsMut<'_>),
    ) -> Columns<'_> {
        let fields = fields.min(MAX_FIELDS);
        let key = Some((owner, pos));
        self.clock += 1;
        let clock = self.clock;
        let hit = self
            .slots
            .iter()
            .position(|s| s.key == key && s.fields == fields);
        let index = hit.unwrap_or_else(|| {
            self.slots
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.used)
                .map_or(0, |(i, _)| i)
        });
        let Some(slot) = self.slots.get_mut(index) else {
            return Columns::EMPTY;
        };
        slot.used = clock;
        if hit.is_none() {
            slot.key = key;
            slot.fields = fields;
            slot.values.clear();
            slot.values.resize(fields * COLUMNS, 0.0);
            fill(&mut ColumnsMut {
                values: &mut slot.values,
            });
        }
        Columns {
            values: &slot.values,
        }
    }

    /// Forgets every cached chunk (the memory is kept).
    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            slot.key = None;
        }
    }
}

impl ColumnSlot {
    const EMPTY: Self = Self {
        key: None,
        used: 0,
        fields: 0,
        values: Vec::new(),
    };
}

/// The 2D fields of single lattice points (a world model sampled every few blocks and
/// interpolated between): each point computed once and read by every density batch and hook
/// that reaches it, whichever chunk asked first. Direct-mapped by the point's coordinates.
#[derive(Debug)]
pub struct LatticeCache {
    slots: Vec<LatticeSlot>,
}

#[derive(Debug, Clone, Copy)]
struct LatticeSlot {
    key: Option<(ColumnOwner, [i32; 2])>,
    values: [f32; LATTICE_FIELDS],
}

impl LatticeCache {
    const fn new() -> Self {
        Self { slots: Vec::new() }
    }

    /// The fields of lattice point `point` (in lattice units) for `owner`: cached, or made by
    /// `fill` in the point's slot. `fill` gets them zeroed.
    #[inline]
    pub fn get_or_fill(
        &mut self,
        owner: ColumnOwner,
        point: [i32; 2],
        fill: impl FnOnce(&mut [f32; LATTICE_FIELDS]),
    ) -> &[f32; LATTICE_FIELDS] {
        const MASK: i32 = (1 << LATTICE_WINDOW_BITS) - 1;
        if self.slots.is_empty() {
            self.slots.resize(
                LATTICE_SLOTS,
                LatticeSlot {
                    key: None,
                    values: [0.0; LATTICE_FIELDS],
                },
            );
        }
        #[expect(clippy::cast_sign_loss, reason = "masked to 0..32")]
        let index = (((point[1] & MASK) << LATTICE_WINDOW_BITS) | (point[0] & MASK)) as usize;
        let key = Some((owner, point));
        // In range: masked to the window, and the slots were made for all of it.
        let slot = &mut self.slots[index];
        if slot.key != key {
            slot.key = key;
            slot.values = [0.0; LATTICE_FIELDS];
            fill(&mut slot.values);
        }
        &slot.values
    }

    /// Forgets every cached point (the memory is kept).
    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            slot.key = None;
        }
    }
}

/// A chunk's column fields, read-only. Column index: `z * 16 + x` (block in chunk).
#[derive(Debug, Clone, Copy)]
pub struct Columns<'a> {
    values: &'a [f32],
}

impl Columns<'_> {
    const EMPTY: Columns<'static> = Columns { values: &[] };

    /// All columns of `field` (empty if there is no such field).
    pub fn field(&self, field: usize) -> &[f32] {
        self.values
            .get(field * COLUMNS..(field + 1) * COLUMNS)
            .unwrap_or(&[])
    }

    /// The value of `field` in column `(x, z)` of the chunk; 0 outside.
    #[inline(always)]
    pub fn get(&self, field: usize, x: usize, z: usize) -> f32 {
        if x >= 16 || z >= 16 {
            return 0.0;
        }
        self.values
            .get(field * COLUMNS + z * 16 + x)
            .copied()
            .unwrap_or(0.0)
    }
}

/// A chunk's column fields being filled. Column index: `z * 16 + x` (block in chunk).
#[derive(Debug)]
pub struct ColumnsMut<'a> {
    values: &'a mut [f32],
}

impl ColumnsMut<'_> {
    /// All columns of `field` (empty if there is no such field).
    pub fn field_mut(&mut self, field: usize) -> &mut [f32] {
        self.values
            .get_mut(field * COLUMNS..(field + 1) * COLUMNS)
            .unwrap_or(&mut [])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POS: ChunkPos = ChunkPos { x: 3, z: -2 };

    fn fill_with(value: f32) -> impl FnOnce(&mut ColumnsMut<'_>) {
        move |c| {
            c.field_mut(0).fill(value);
            if let Some(v) = c.field_mut(1).get_mut(17) {
                *v = value * 2.0;
            }
        }
    }

    #[test]
    fn fills_once_per_owner_and_chunk() {
        let mut cache = ColumnCache::new();
        let owner = ColumnOwner::unique();
        let first = cache.get_or_fill(owner, POS, 2, fill_with(1.0));
        assert_eq!(first.get(0, 5, 5), 1.0);
        assert_eq!(first.get(1, 1, 1), 2.0);
        assert_eq!(first.get(1, 16, 0), 0.0);
        let again = cache.get_or_fill(owner, POS, 2, |_| panic!("cached"));
        assert_eq!(again.field(0).len(), COLUMNS);

        let other = ColumnOwner::unique();
        let theirs = cache.get_or_fill(other, POS, 2, fill_with(3.0));
        assert_eq!(theirs.get(0, 0, 0), 3.0);
    }

    #[test]
    fn evicts_the_least_recently_used_chunk() {
        let mut cache = ColumnCache::new();
        let owner = ColumnOwner::unique();
        for x in 0..=i32::try_from(COLUMN_SLOTS).unwrap() {
            let value = f32::from(u8::try_from(x).unwrap());
            cache.get_or_fill(owner, ChunkPos { x, z: 0 }, 1, fill_with(value));
        }
        // Chunk 0 was the oldest: filled again, zeroed first.
        let refilled = cache.get_or_fill(owner, ChunkPos { x: 0, z: 0 }, 1, |c| {
            assert_eq!(c.field_mut(0), &[0.0; COLUMNS]);
        });
        assert_eq!(refilled.get(0, 0, 0), 0.0);
        // Chunk 4 is still cached.
        let kept = cache.get_or_fill(owner, ChunkPos { x: 4, z: 0 }, 1, |_| panic!("cached"));
        assert_eq!(kept.get(0, 0, 0), 4.0);
    }

    #[test]
    fn fields_are_capped() {
        let mut cache = ColumnCache::new();
        let c = cache.get_or_fill(ColumnOwner::unique(), POS, 99, |_| {});
        assert_eq!(c.field(MAX_FIELDS - 1).len(), COLUMNS);
        assert_eq!(c.field(MAX_FIELDS).len(), 0);
    }

    #[test]
    fn lattice_points_fill_once_per_owner_and_point() {
        let mut cache = LatticeCache::new();
        let owner = ColumnOwner::unique();
        let fill = |value: f32| move |v: &mut [f32; LATTICE_FIELDS]| v[1] = value;
        assert_eq!(cache.get_or_fill(owner, [-3, 7], fill(1.0))[1], 1.0);
        assert_eq!(
            cache.get_or_fill(owner, [-3, 7], |_| panic!("cached"))[1],
            1.0
        );
        // The same slot, another point or owner: filled again.
        assert_eq!(cache.get_or_fill(owner, [29, 7], fill(2.0))[1], 2.0);
        assert_eq!(
            cache.get_or_fill(ColumnOwner::unique(), [29, 7], fill(3.0))[1],
            3.0
        );
        cache.clear();
        assert_eq!(cache.get_or_fill(owner, [29, 7], fill(4.0))[1], 4.0);
    }

    #[test]
    fn nested_scratch_is_a_fresh_one() {
        with_scratch(|outer| {
            outer.values(8).fill(1.0);
            with_scratch(|inner| assert_eq!(inner.values(8).len(), 8));
            assert_eq!(outer.values(8), &[1.0; 8]);
        });
    }
}
