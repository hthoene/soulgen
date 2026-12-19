//! Glowing lakes: sea pickles and glow lichen on the bed of a lake, shroomlight set into its
//! banks at the waterline and moss on its shore, thinning out towards the edge of the glowing
//! part. Only still water is replaced, by waterlogged blocks; nothing is dug.

use soulgen_core::object::{Ground, Object};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::Lobes;
use soulgen_noise::hash::{self, mix64};

use super::{Blocks, Role, centre, chance, extent, int, param};
use crate::flora::shape::f;
use crate::wonders::Wonder;

/// How far above the water a bank reaches, in blocks.
const BANK: f32 = 2.5;
/// The deepest water sea pickles grow in.
const PICKLE_DEPTH: i32 = 12;
/// How far down from the water's surface the bed is looked for.
const BED_DEPTH: i32 = 32;

/// The object of glowing lake `w`: its glowing part, around the lake's centre.
pub(super) fn objects(w: &Wonder, found: &mut dyn FnMut(Object)) {
    found(Object {
        extent: extent((w.x, w.z), w.radius, (-4096, 4096)),
        seed: w.seed,
        params: Role::Lake.params(&[param(w.radius)]),
    });
}

/// Draws lake `o`.
pub(super) fn draw(b: &Blocks, o: &Object, ground: &Ground<'_>, c: &mut Canvas<'_, '_>) {
    let Some([x0, z0, x1, z1]) = o.extent.within(c.clip()) else {
        return;
    };
    let (cx, cz) = centre(o);
    let r = f(int(o.params[1])).max(4.0);
    let lobes = Lobes::new(mix64(o.seed), 2, 5);
    for z in z0..=z1 {
        for x in x0..=x1 {
            let (dx, dz) = (f(x - cx), f(z - cz));
            // Random lobes inside the footprint, the edge dithered by a block or so.
            let ragged = hash::unit(hash::at2(o.seed ^ 0x7a99, x, z));
            let rim = r * (1.0 + 0.2 * lobes.towards(dx, dz)) / 1.2 - ragged;
            let d = dx.hypot(dz) / rim.max(1.0);
            if d > 1.0 {
                continue;
            }
            let fall = 1.0 - d * d;
            let (Some(height), Some(level)) = (ground.height(x, z), ground.water_level(x, z))
            else {
                continue;
            };
            if level > height + 0.5 {
                bed(b, o.seed, c, [x, z], (level, fall));
            } else if level > height - BANK {
                bank(b, o.seed, c, [x, z], (level, fall));
            }
        }
    }
}

/// Sea pickles or glow lichen on the bed of column `x, z` under water at `level`.
fn bed(b: &Blocks, seed: u64, c: &mut Canvas<'_, '_>, [x, z]: [i32; 2], (level, fall): (f32, f64)) {
    let mut y = int(level.ceil()) + 1;
    let lowest = y - BED_DEPTH;
    while y > lowest && c.get(x, y, z) != Some(b.water) {
        y -= 1;
    }
    let surface = y;
    while y > lowest && c.get(x, y, z) == Some(b.water) {
        y -= 1;
    }
    let spot = c.spot(x, y, z);
    if y == surface || !(spot.is_ground() || spot == Spot::Rock) {
        return;
    }
    let u = chance(seed, x, y, z);
    let block = if u < 0.06 * fall && surface - y <= PICKLE_DEPTH {
        let n = round_down(chance(seed ^ 1, x, y, z) * 4.0);
        b.pickles.get(n).copied()
    } else if u < 0.35 * fall {
        Some(b.lichen_wet)
    } else {
        None
    };
    if let Some(block) = block {
        c.place(x, y + 1, z, block, Layer::Submerged);
    }
}

/// Shroomlight just under the waterline or moss on the bank of column `x, z` beside water at `level`.
fn bank(
    b: &Blocks,
    seed: u64,
    c: &mut Canvas<'_, '_>,
    [x, z]: [i32; 2],
    (level, fall): (f32, f64),
) {
    let waterline = int(level.ceil()) - 1;
    let Some((y, spot)) = c.ground(x, z, waterline + 4, waterline - 1) else {
        return;
    };
    let u = chance(seed ^ 2, x, 0, z);
    if u < 0.08 * fall {
        // Just under the water's surface, in the bank's side.
        let line = c.spot(x, waterline - 1, z);
        if y >= waterline && (line.is_ground() || line == Spot::Rock) {
            c.place(x, waterline - 1, z, b.shroomlight, Layer::Rock);
        }
    } else if u < 0.4 * fall && spot == Spot::Soil {
        c.place(x, y, z, b.moss, Layer::Ground);
        if chance(seed ^ 3, x, y, z) < 0.3 {
            c.place(x, y + 1, z, b.moss_carpet, Layer::Decor);
        }
    }
}

/// `v` in `[0, 4)` as an index.
fn round_down(v: f64) -> usize {
    usize::try_from(crate::flora::shape::round(v.floor())).unwrap_or(0)
}
