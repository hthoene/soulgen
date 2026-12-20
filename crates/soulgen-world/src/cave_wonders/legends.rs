//! Linings of the legendary caverns: the crystal heart's geode shells and crystals, the frozen
//! cathedral's ice.

use soulgen_core::tree::Layer;
use soulgen_noise::{gradient2, gradient3};

use super::blocks::FACES;
use super::dress::{columns, inside, spires};
use super::{Paint, chance};
use crate::caves::Sited;

/// Blocks behind the crystal heart's air its shells reach: amethyst, calcite, smooth basalt.
const SHELLS: [f64; 3] = [1.6, 3.4, 5.5];
/// The most blocks beyond its span a shell reaches.
const SHELL_BLOCKS: i32 = 7;
/// The share of open blocks beside amethyst a bud or cluster grows in.
const BUDS: f64 = 0.4;
/// How narrow the frozen falls are: the share of the walls they cover.
const FALLS: f64 = 0.62;
/// The most blocks between a frozen fall's floor and ceiling: they hang near the walls.
const FALL_ROOM: i32 = 22;

/// The crystal heart: its rock in shells by depth behind its air, buds and clusters on every
/// face of its amethyst, giant spires. Never budding amethyst; never ores (they are not rock).
pub(super) fn heart(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let b = p.blocks;
    columns(p, sited, |p, x, z, (lo, hi)| {
        for y in lo - SHELL_BLOCKS..=hi + SHELL_BLOCKS {
            if !p.rock(x, y, z) {
                continue;
            }
            let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
            let d = f64::from(sited.shape.carve(fx, fy, fz));
            // Its shells swell and thin, never an even band.
            let n = 0.9 * gradient3(seed, fx / 7.0, fy / 6.0, fz / 7.0);
            let shell = if d < SHELLS[0] + n {
                b.amethyst
            } else if d < SHELLS[1] + n {
                b.calcite
            } else if d < SHELLS[2] + n {
                b.smooth_basalt
            } else {
                continue;
            };
            p.put(x, y, z, shell, Layer::Rock);
        }
        for y in lo..=hi {
            if !p.open(x, y, z) || chance(seed ^ 0x11, x, y, z) >= BUDS {
                continue;
            }
            // Pointing away from the amethyst it grows on.
            let Some(face) = FACES.iter().position(|d| {
                p.canvas.get(x - d[0], y - d[1], z - d[2]) == Some(b.amethyst)
            }) else {
                continue;
            };
            if let Some(bud) = b.crystal(chance(seed ^ 0x12, x, y, z), face) {
                p.put(x, y, z, bud, Layer::Decor);
            }
        }
    });
    spires(p, sited, seed);
}

/// The frozen cathedral: packed and blue ice with snow on every face of rock bordering its air
/// (its columns too), a floor of blue ice, frozen falls hanging down its walls.
pub(super) fn frozen(p: &mut Paint<'_, '_>, sited: &Sited, seed: u64) {
    let b = p.blocks;
    columns(p, sited, |p, x, z, (lo, hi)| {
        let (fx, fz) = (f64::from(x), f64::from(z));
        let fall = gradient2(seed ^ 0x21, fx / 5.0, fz / 5.0) > FALLS;
        for y in lo..=hi {
            if !p.rock(x, y, z)
                || !FACES.iter().any(|d| p.open(x + d[0], y + d[1], z + d[2]))
                || !inside(sited, x, y, z)
            {
                continue;
            }
            let n = gradient3(
                seed,
                fx / 11.0,
                f64::from(y) / 7.0,
                fz / 11.0,
            ) + 0.3 * (chance(seed ^ 0x22, x, y, z) - 0.5);
            let floor = p.open(x, y + 1, z);
            let lining = match (floor, n) {
                (true, n) if n < -0.5 => b.snow,
                (true, n) if n < -0.15 => b.packed_ice,
                (true, _) => b.blue_ice,
                (false, n) if n > 0.35 => b.blue_ice,
                (false, n) if n < -0.55 => b.snow,
                (false, _) => b.packed_ice,
            };
            p.put(x, y, z, lining, Layer::Rock);
        }
        if fall {
            frozen_fall(p, x, z, (lo, hi), seed);
        }
    });
}

/// A frozen fall in column `(x, z)`: ice from the ceiling down to the floor where they lie
/// close, by the walls.
fn frozen_fall(p: &mut Paint<'_, '_>, x: i32, z: i32, (lo, hi): (i32, i32), seed: u64) {
    let b = p.blocks;
    let Some(ceiling) = (lo..=hi).rev().find(|&y| p.open(x, y, z) && !p.open(x, y + 1, z))
    else {
        return;
    };
    let Some(floor) = (lo..=ceiling).rev().find(|&y| !p.open(x, y, z)) else {
        return;
    };
    // Only along a wall: rock beside it halfway up (never across a passage).
    let mid = i32::midpoint(floor, ceiling);
    let wall = [[1, 0], [-1, 0], [0, 1], [0, -1]]
        .iter()
        .any(|[dx, dz]| p.rock(x + dx, mid, z + dz));
    if ceiling - floor > FALL_ROOM || !wall {
        return;
    }
    for y in floor + 1..=ceiling {
        let clear = chance(seed ^ 0x23, x, y, z) < 0.25;
        p.put(x, y, z, if clear { b.ice } else { b.packed_ice }, Layer::Rock);
    }
}
