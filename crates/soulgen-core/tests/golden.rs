//! Golden and determinism tests of the foundations every world is built on: a change here
//! changes every world, so it is deliberate and bumps the configuration version.

use soulgen_core::cache::Cache;
use soulgen_core::testing::{assert_golden, assert_order_independent, hash_area, hash_volume};
use soulgen_noise::{Cells, Fractal, FractalParams, Warp, gradient2, gradient3};

const SEED: u64 = 0x005e_ed0f_5011_6e17;

/// The pinned hashes, in the order of the fields in `noise_goldens`.
const GOLDENS: [(&str, u64); 8] = [
    ("gradient2", 0xa803_a784_f0f8_500d),
    ("gradient3", 0xee71_b1c5_3905_45f4),
    ("fbm2", 0x85a0_6048_1327_110d),
    ("fbm3", 0x40c6_4101_2cdd_d8e0),
    ("ridged2", 0xe9ef_f488_7941_e62a),
    ("ridged3", 0xfe86_1adb_25eb_d00e),
    ("warp2", 0xd32c_bbb9_ee56_8aa0),
    ("cells", 0xb606_5711_3536_35ad),
];

fn fractal() -> Fractal {
    Fractal::new(SEED, FractalParams::default())
}

#[test]
fn noise_goldens() {
    let f = fractal();
    let warp = Warp::new(SEED, FractalParams::default(), 32.0);
    let cells = Cells::new(SEED, 0.65);
    let at = |v: i32| f64::from(v) * 0.37;
    let actual = [
        (
            "gradient2",
            hash_area((-64, -64), 128, 1, |x, z| gradient2(SEED, at(x), at(z))),
        ),
        (
            "gradient3",
            hash_volume([-16, -64, -16], [32, 32, 32], 1, |x, y, z| {
                gradient3(SEED, at(x), at(y), at(z))
            }),
        ),
        (
            "fbm2",
            hash_area((-512, 300), 1024, 4, |x, z| {
                f.sample2(f64::from(x), f64::from(z))
            }),
        ),
        (
            "fbm3",
            hash_volume([0, -64, 0], [64, 64, 64], 2, |x, y, z| {
                f.sample3(f64::from(x), f64::from(y), f64::from(z))
            }),
        ),
        (
            "ridged2",
            hash_area((-512, 300), 1024, 4, |x, z| {
                f.ridged2(f64::from(x), f64::from(z))
            }),
        ),
        (
            "ridged3",
            hash_volume([0, -64, 0], [64, 64, 64], 2, |x, y, z| {
                f.ridged3(f64::from(x), f64::from(y), f64::from(z))
            }),
        ),
        (
            "warp2",
            hash_area((0, 0), 256, 2, |x, z| {
                let (a, b) = warp.warp2(f64::from(x), f64::from(z));
                a - b
            }),
        ),
        (
            "cells",
            hash_area((-300, -300), 600, 3, |x, z| {
                let s = cells.sample2(f64::from(x) / 64.0, f64::from(z) / 64.0);
                s.f2 - s.f1 + f64::from(s.cell.0)
            }),
        ),
    ];
    for ((name, actual), (golden_name, golden)) in actual.into_iter().zip(GOLDENS) {
        assert_eq!(name, golden_name);
        assert_golden(name, actual, golden);
    }
}

#[test]
fn noise_is_order_and_thread_independent() {
    let f = fractal();
    let positions: Vec<[i32; 3]> = (0..2_000)
        .map(|i| [i * 37 - 30_000, i % 320 - 64, i * -53])
        .collect();
    assert_order_independent(&positions, |[x, y, z]| {
        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
        (f.sample2(x, z).to_bits(), f.ridged3(x, y, z).to_bits())
    });
}

#[test]
fn cached_values_are_order_and_thread_independent() {
    let cache = Cache::new(8);
    let positions: Vec<(i32, i32)> = (0..500).map(|i| (i % 23, i % 7)).collect();
    assert_order_independent(&positions, |key| {
        *cache.get_or_compute(key, || key.0 * 1000 + key.1)
    });
}
