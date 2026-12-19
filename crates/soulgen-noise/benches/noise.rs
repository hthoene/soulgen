//! Micro benchmarks of the noise kernels, in nanoseconds per call (release profile):
//! `cargo bench -p soulgen-noise`. Inputs walk a 1024-wide area so caches and branch
//! predictors see realistic variety.

use std::hint::black_box;
use std::time::Instant;

use soulgen_noise::{Cells, Fractal, FractalParams, Warp, gradient2, gradient3};

const SEED: u64 = 0x5eed;
const N: u32 = 2_000_000;

fn main() {
    let at = |i: u32| (f64::from(i % 1024), f64::from(i / 1024));
    let fbm = |octaves| {
        Fractal::new(
            SEED,
            FractalParams {
                octaves,
                ..FractalParams::default()
            },
        )
    };
    let (fbm4, fbm6) = (fbm(4), fbm(6));
    let warp = Warp::new(
        SEED,
        FractalParams {
            octaves: 3,
            ..FractalParams::default()
        },
        32.0,
    );
    let cells = Cells::new(SEED, 0.65);

    bench("gradient2", N, |i| {
        let (x, z) = at(i);
        gradient2(SEED, x * 0.031, z * 0.031)
    });
    bench("gradient3", N, |i| {
        let (x, z) = at(i);
        gradient3(SEED, x * 0.031, z * 0.017, z * 0.031)
    });
    bench("fractal sample2, 4 octaves", N, |i| {
        let (x, z) = at(i);
        fbm4.sample2(x, z)
    });
    bench("fractal sample3, 4 octaves", N, |i| {
        let (x, z) = at(i);
        fbm4.sample3(x, z * 0.5, z)
    });
    bench("fractal ridged2, 6 octaves", N, |i| {
        let (x, z) = at(i);
        fbm6.ridged2(x, z)
    });
    bench("warp2, 3 octaves", N, |i| {
        let (x, z) = at(i);
        let (wx, wz) = warp.warp2(x, z);
        wx + wz
    });
    bench("cells sample2", N, |i| {
        let (x, z) = at(i);
        cells.sample2(x / 64.0, z / 64.0).f1
    });
    // A chunk's 256 columns of a 6-octave height field: the scale of a density batch.
    bench("chunk: 256 x sample2, 6 oct", N / 256, |i| {
        let mut sum = 0.0;
        for c in 0..256 {
            let x = f64::from(i % 64 * 16 + c % 16);
            let z = f64::from(i / 64 * 16 + c / 16);
            sum += fbm6.sample2(x, z);
        }
        sum
    });
}

/// Runs `f` for `iterations` inputs, five times after a warm-up, and prints the best time
/// per call: the least disturbed run.
fn bench(name: &str, iterations: u32, mut f: impl FnMut(u32) -> f64) {
    let mut sink = 0.0;
    for i in 0..iterations / 10 {
        sink += f(i);
    }
    let mut best = f64::INFINITY;
    for _ in 0..5 {
        let start = Instant::now();
        for i in 0..iterations {
            sink += f(i);
        }
        best = best.min(start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations));
    }
    black_box(sink);
    println!("{name:<28} {best:>10.1} ns");
}
