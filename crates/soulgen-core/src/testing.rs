//! Helpers for golden and determinism tests of every crate (`docs/CODE_GUIDELINES.md`,
//! "Testing"); not used by generation.
//!
//! - Golden tests pin a hash of a field over a fixed area for a fixed seed:
//!   `assert_golden("continents", hash_area(...), 0x...)`. A deliberate change of generated
//!   terrain updates the golden in the same commit (the failure message prints the new value).
//! - Determinism tests check that values do not depend on call order or thread count:
//!   [`assert_order_independent`].

use std::fmt::Debug;

use soulgen_noise::hash::{self, mix64};

use crate::block::BlockId;
use crate::field::{ColumnSample, FieldSet, WorldModel};
use crate::object::{Extent, Ground, LargeObject, OBJECT_PARAMS, Object};
use crate::role::Bounds;
use crate::sculpt::{Aabb, Blend, SCULPTURE_PARAMS, Sculpt, Sculpture};
use crate::tree::{Canvas, Layer};

/// A platform-independent hash of a sequence of values, by their bits.
#[derive(Debug, Clone, Copy)]
pub struct FieldHash(u64);

impl FieldHash {
    /// An empty hash.
    pub const fn new() -> Self {
        Self(0x5f3c_2a1d_9e4b_7c60)
    }

    /// Adds a 64-bit value.
    pub fn add_u64(&mut self, v: u64) {
        self.0 = mix64(self.0 ^ v).wrapping_add(v.rotate_left(17));
    }

    /// Adds a 32-bit value.
    pub fn add_u32(&mut self, v: u32) {
        self.add_u64(u64::from(v));
    }

    /// Adds an `f64` by its bits.
    pub fn add_f64(&mut self, v: f64) {
        self.add_u64(v.to_bits());
    }

    /// Adds an `f32` by its bits.
    pub fn add_f32(&mut self, v: f32) {
        self.add_u32(v.to_bits());
    }

    /// The hash.
    pub const fn finish(&self) -> u64 {
        mix64(self.0)
    }
}

impl Default for FieldHash {
    fn default() -> Self {
        Self::new()
    }
}

/// The hash of `field` over the `size × size` columns from `(x0, z0)`, every `step` blocks,
/// rows of x inside z.
pub fn hash_area(
    (x0, z0): (i32, i32),
    size: i32,
    step: i32,
    mut field: impl FnMut(i32, i32) -> f64,
) -> u64 {
    let mut hash = FieldHash::new();
    let step = step.max(1);
    for z in (z0..z0 + size).step_by(step.unsigned_abs() as usize) {
        for x in (x0..x0 + size).step_by(step.unsigned_abs() as usize) {
            hash.add_f64(field(x, z));
        }
    }
    hash.finish()
}

/// The hash of `field` over the box `min .. min + size`, every `step` blocks, x inside z
/// inside y.
pub fn hash_volume(
    min: [i32; 3],
    size: [i32; 3],
    step: i32,
    mut field: impl FnMut(i32, i32, i32) -> f64,
) -> u64 {
    let mut hash = FieldHash::new();
    let step = step.max(1).unsigned_abs() as usize;
    for y in (min[1]..min[1] + size[1]).step_by(step) {
        for z in (min[2]..min[2] + size[2]).step_by(step) {
            for x in (min[0]..min[0] + size[0]).step_by(step) {
                hash.add_f64(field(x, y, z));
            }
        }
    }
    hash.finish()
}

/// Fails with the actual hash in the message if it is not the golden one.
#[track_caller]
pub fn assert_golden(name: &str, actual: u64, golden: u64) {
    assert!(
        actual == golden,
        "golden \"{name}\" changed: {actual:#018x} (was {golden:#018x}); \
         if the change is deliberate, update the golden and say so in the commit"
    );
}

/// A sculpt of balls at given places, for tests of sculpts and the terrain: each sculpture's
/// `params` are its centre and radius.
#[derive(Debug, Clone, Default)]
pub struct Ball(pub Vec<Sculpture>);

impl Ball {
    /// A ball sculpture around `center` with `radius` (blocks).
    pub fn sculpture(center: [f32; 3], radius: f32, blend: Blend) -> Sculpture {
        let mut params = [0.0; SCULPTURE_PARAMS];
        params[..3].copy_from_slice(&center);
        params[3] = radius;
        Sculpture {
            bounds: Aabb {
                min: center.map(|c| c - radius - 1.0),
                max: center.map(|c| c + radius + 1.0),
            },
            blend,
            seed: 0,
            params,
        }
    }
}

impl Sculpt for Ball {
    fn name(&self) -> &'static str {
        "ball"
    }

    fn sculptures(&self, area: Bounds, _: &dyn WorldModel, found: &mut dyn FnMut(Sculpture)) {
        for s in &self.0 {
            if s.bounds.columns().overlaps(&area) {
                found(*s);
            }
        }
    }

    fn shape(&self, s: &Sculpture, pos: [f32; 3]) -> f32 {
        let d = (0..3).map(|a| (pos[a] - s.params[a]).powi(2)).sum::<f32>();
        s.params[3] - d.sqrt()
    }
}

/// Large objects for tests and demos of [`crate::object`]: giant toadstools, a stem standing on
/// the model's ground under a wavy domed cap, wider than the populate step reaches. Each
/// object's `params` are the ground height at its centre and the radius of its cap.
#[derive(Debug, Clone)]
pub struct Toadstool {
    /// The columns of the stems' centres.
    pub at: Vec<[i32; 2]>,
    /// The radius of the caps, in blocks (at least 4).
    pub radius: i32,
    /// The block of the stems.
    pub stem: BlockId,
    /// The block of the caps.
    pub cap: BlockId,
}

impl Toadstool {
    /// How far its stem reaches below the ground at its centre, at most: down a slope.
    const ROOT: i32 = 16;
}

impl LargeObject for Toadstool {
    fn name(&self) -> &'static str {
        "toadstool"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        let r = self.radius.max(4);
        for &[x, z] in &self.at {
            let reach = r + r / 4;
            let near = Extent {
                min: [x - reach, 0, z - reach],
                max: [x + reach, 0, z + reach],
            };
            if !near.overlaps(area) {
                continue;
            }
            let ground = model.column(x, z).height;
            let base = block(ground);
            let mut params = [0.0; OBJECT_PARAMS];
            params[0] = ground;
            params[1] = f32::from(i16::try_from(r).unwrap_or(i16::MAX));
            found(Object {
                extent: Extent {
                    min: [near.min[0], base - Self::ROOT, near.min[2]],
                    max: [near.max[0], base + 3 * r, near.max[2]],
                },
                seed: hash::at2(0x70ad, x, z),
                params,
            });
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        let Some([x0, z0, x1, z1]) = object.extent.within(canvas.clip()) else {
            return;
        };
        let e = &object.extent;
        let (r, base) = (object.params[1], block(object.params[0]));
        let (cx, cz) = (
            i32::midpoint(e.min[0], e.max[0]),
            i32::midpoint(e.min[2], e.max[2]),
        );
        let crown = base + 2 * block(r);
        let phase = hash::unit(object.seed);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let (dx, dz) = (f64::from(x - cx), f64::from(z - cz));
                let d = dx.hypot(dz);
                if d <= f64::from(r) / 4.0 {
                    let floor = ground
                        .height(x, z)
                        .map_or(base, block)
                        .max(base - Self::ROOT);
                    for y in floor..crown {
                        canvas.place(x, y, z, self.stem, Layer::Log);
                    }
                }
                // The cap's rim waves around it: five lobes, turned by the object's seed.
                let angle = dz.atan2(dx) + std::f64::consts::TAU * phase;
                let rim = f64::from(r) * (1.0 + 0.2 * (5.0 * angle).sin());
                if d <= rim {
                    let top =
                        crown + block32((1.0 - (d / rim).powi(2)).sqrt() * f64::from(r) * 0.7);
                    for y in (top - 2).max(crown)..=top {
                        canvas.place(x, y, z, self.cap, Layer::Log);
                    }
                }
            }
        }
    }
}

/// The block holding height `y`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "heights stay far inside i32"
)]
fn block(y: f32) -> i32 {
    y.floor() as i32
}

/// The block holding `v`, from a 64-bit value.
#[expect(
    clippy::cast_possible_truncation,
    reason = "heights stay far inside i32"
)]
fn block32(v: f64) -> i32 {
    v.floor() as i32
}

/// A world model whose ground lies flat at the given height, for tests that need one.
#[derive(Debug, Clone, Copy)]
pub struct FlatModel(pub i16);

impl WorldModel for FlatModel {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for o in out.iter_mut().take(positions.len()) {
            o.height = f32::from(self.0);
        }
    }
}

/// Checks that `f` gives every position the same value whether the positions are visited in
/// order, in reverse or interleaved over four threads.
#[track_caller]
pub fn assert_order_independent<P, T>(positions: &[P], f: impl Fn(P) -> T + Sync)
where
    P: Copy + Sync + Debug,
    T: PartialEq + Debug + Send,
{
    const THREADS: usize = 4;
    let forward: Vec<T> = positions.iter().map(|&p| f(p)).collect();

    let mut reverse: Vec<T> = positions.iter().rev().map(|&p| f(p)).collect();
    reverse.reverse();
    compare("reverse order", positions, &forward, &reverse);

    let mut threaded: Vec<Option<T>> = positions.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let f = &f;
                scope.spawn(move || {
                    let mine = positions.iter().enumerate().skip(t).step_by(THREADS);
                    mine.map(|(i, &p)| (i, f(p))).collect::<Vec<_>>()
                })
            })
            .collect();
        for handle in handles {
            for (i, value) in handle.join().into_iter().flatten() {
                threaded[i] = Some(value);
            }
        }
    });
    let threaded: Vec<T> = threaded.into_iter().flatten().collect();
    assert_eq!(threaded.len(), positions.len(), "a thread failed");
    compare("four threads", positions, &forward, &threaded);
}

#[track_caller]
fn compare<P: Debug, T: PartialEq + Debug>(how: &str, positions: &[P], expected: &[T], got: &[T]) {
    for ((p, e), g) in positions.iter().zip(expected).zip(got) {
        assert!(e == g, "{how}: {p:?} gave {g:?} instead of {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_depend_on_values_and_order() {
        let a = hash_area((0, 0), 8, 1, |x, z| f64::from(x - z));
        let b = hash_area((0, 0), 8, 1, |x, z| f64::from(z - x));
        assert_ne!(a, b);
        assert_eq!(a, hash_area((0, 0), 8, 1, |x, z| f64::from(x - z)));
        let v = hash_volume([0, -4, 0], [4, 4, 4], 2, |x, y, z| f64::from(x + y * z));
        assert_ne!(
            v,
            hash_volume([0, -4, 0], [4, 4, 4], 2, |x, y, z| f64::from(x * y + z))
        );
    }

    #[test]
    fn pure_functions_are_order_independent() {
        let positions: Vec<(i32, i32)> = (0..100).map(|i| (i, -i)).collect();
        assert_order_independent(&positions, |(x, z)| x * 31 + z);
    }

    #[test]
    #[should_panic(expected = "golden \"field\" changed")]
    fn golden_failures_name_the_field() {
        assert_golden("field", 1, 2);
    }
}
