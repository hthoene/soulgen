//! The diamond guard: diamond ore a cavern lays bare turns back into the stone around it, so
//! the great spaces underground do not make diamonds easier to find than the ore settings say
//! (`docs/design/caves.md`, section 6: exposed diamonds at most half Vanilla's).
//!
//! Only ore touching air within a few blocks of a cavern's planned air is hidden; ore Vanilla's
//! own caves lay bare elsewhere stays, as does every ore inside the rock.

use soulgen_core::chunk::ChunkData;
use soulgen_core::tree::STRUCTURE_MARGIN;

use super::blocks::{Blocks, FACES};
use crate::caves::Sited;

/// How far outside a cavern's planned air an exposed ore still counts as laid bare by it.
const NEAR: f32 = 3.0;
/// Diamond ore lies at most this far above the dimension's minimum (Overworld: Y 16).
const DIAMOND_BAND: i32 = 80;

/// Hides the diamond ore of `chunk` that `sited` lays bare.
pub(super) fn hide_diamonds(b: &Blocks, sited: &Sited, chunk: &mut ChunkData<'_>) {
    let [bx0, by0, bz0, bx1, by1, bz1] = sited.shape.bounds();
    let r = i32::try_from(chunk.radius).unwrap_or(0);
    let (ax, az) = ((chunk.pos.x - r) * 16, (chunk.pos.z - r) * 16);
    let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
    let y0 = by0.max(chunk.min_y);
    let y1 = by1.min(chunk.min_y + DIAMOND_BAND);
    let local = |v: i32, origin: i32| usize::try_from(v - origin).ok();
    for z in z0.max(bz0)..=(z0 + 15).min(bz1) {
        for x in x0.max(bx0)..=(x0 + 15).min(bx1) {
            let (Some(lx), Some(lz)) = (local(x, ax), local(z, az)) else {
                continue;
            };
            for y in y0..=y1 {
                let Some(here) = chunk.get(lx, y, lz) else {
                    continue;
                };
                let stone = if here == b.deep_diamond {
                    b.deepslate
                } else if here == b.diamond {
                    b.stone
                } else {
                    continue;
                };
                let exposed = FACES.iter().any(|d| {
                    let (nx, nz) = (local(x + d[0], ax), local(z + d[2], az));
                    nx.zip(nz)
                        .and_then(|(nx, nz)| chunk.get(nx, y + d[1], nz))
                        .is_some_and(|n| b.is_open(n))
                });
                let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
                if exposed && sited.shape.carve(fx, fy, fz) < NEAR && !in_structure(chunk, x, y, z)
                {
                    chunk.set(lx, y, lz, stone);
                }
            }
        }
    }
}

/// Whether `(x, y, z)` lies in a structure piece or within [`STRUCTURE_MARGIN`] of one.
fn in_structure(chunk: &ChunkData<'_>, x: i32, y: i32, z: i32) -> bool {
    let m = STRUCTURE_MARGIN;
    chunk.structures.iter().any(|s| {
        (s.min[0] - m..=s.max[0] + m).contains(&x)
            && (s.min[1] - m..=s.max[1] + m).contains(&y)
            && (s.min[2] - m..=s.max[2] + m).contains(&z)
    })
}
