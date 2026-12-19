//! The built-in tree species, one module each, and what several of them share.

pub(super) mod acacia;
pub(super) mod azalea;
pub(super) mod birch;
pub(super) mod cherry;
pub(super) mod dark_oak;
pub(super) mod huge_mushroom;
pub(super) mod jungle;
pub(super) mod mangrove;
pub(super) mod oak;
pub(super) mod pale_oak;
pub(super) mod poplar;
pub(super) mod spruce;

use soulgen_core::block::{BiomeId, Resolver};

use super::shape::{Rng, f};

/// cos 22.5° and sin 22.5°.
const C: f64 = 0.923_879_532_511_286_7;
const S: f64 = 0.382_683_432_365_089_8;
/// cos 45°.
const D: f64 = core::f64::consts::FRAC_1_SQRT_2;

/// Unit vectors of 16 compass directions, 22.5° apart (exact constants: no trigonometry at
/// run time).
#[rustfmt::skip] // A table of numbers: one direction per line would hide its symmetry.
const COMPASS: [[f64; 2]; 16] = [
    [1.0, 0.0], [C, S], [D, D], [S, C], [0.0, 1.0], [-S, C], [-D, D], [-C, S],
    [-1.0, 0.0], [-C, -S], [-D, -D], [-S, -C], [0.0, -1.0], [S, -C], [D, -D], [C, -S],
];

/// The `i`-th of `n` directions spread around the compass from a random start, each turned
/// by up to one step: branches growing to all sides.
fn spread(rng: &mut Rng, start: usize, i: usize, n: usize) -> [f64; 2] {
    let wobble = rng.int(-1, 1);
    let base = i32::try_from((start + i * 16 / n.max(1)) % 16).unwrap_or(0);
    let index = usize::try_from((base + wobble).rem_euclid(16)).unwrap_or(0);
    COMPASS[index]
}

/// A point `length` blocks from `from` horizontally along `dir` and `rise` blocks up.
fn reach(from: [f64; 3], dir: [f64; 2], length: f64, rise: f64) -> [f64; 3] {
    [
        from[0] + dir[0] * length,
        from[1] + rise,
        from[2] + dir[1] * length,
    ]
}

/// The centre of the trunk of `width` columns at `(x, y, z)`.
fn centre(x: i32, y: i32, z: i32, width: i32) -> [f64; 3] {
    let half = f(width - 1) / 2.0;
    [f(x) + half, f(y), f(z) + half]
}

/// A biome some species style themselves by (swamp oaks with vines), if the world has it.
fn biome(resolver: &dyn Resolver, name: &str) -> Option<BiomeId> {
    resolver.biome(&format!("minecraft:{name}")).ok()
}

/// Whether `biome` is one of `list`.
fn among(list: &[Option<BiomeId>], biome: u32) -> bool {
    list.iter().flatten().any(|b| b.0 == biome)
}
