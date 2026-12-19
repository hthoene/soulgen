//! Micro benchmarks of the shared caches and the per-thread scratch, in nanoseconds per call
//! (release profile): `cargo bench -p soulgen-core`.

use std::hint::black_box;
use std::time::Instant;

use soulgen_core::cache::Cache;
use soulgen_core::pos::ChunkPos;
use soulgen_core::scratch::{COLUMN_SLOTS, ColumnOwner, with_scratch};

const N: u32 = 2_000_000;

fn main() {
    let cache: Cache<(i32, i32), [f32; 16]> = Cache::new(128);
    for k in 0..128 {
        cache.get_or_compute((k % 16, k / 16), || [0.0; 16]);
    }
    let key = |i: u32| {
        let k = i32::try_from(i % 128).unwrap_or(0);
        (k % 16, k / 16)
    };
    bench("cache hit (128 entries)", N, |i| {
        f64::from(cache.get_or_compute(key(i), || [1.0; 16])[0])
    });
    let small: Cache<i32, f32> = Cache::new(8);
    bench("cache miss with eviction", N, |i| {
        let k = i32::try_from(i).unwrap_or(0);
        f64::from(*small.get_or_compute(k, || 1.0))
    });

    let owner = ColumnOwner::unique();
    let chunk = |i: u32| ChunkPos {
        x: i32::try_from(i % 2).unwrap_or(0),
        z: 0,
    };
    bench("columns hit (with_scratch)", N, |i| {
        with_scratch(|s| {
            let c = s.columns().get_or_fill(owner, chunk(i), 8, |_| {});
            f64::from(c.get(3, 5, 7))
        })
    });
    let cycle = u32::try_from(COLUMN_SLOTS + 1).unwrap_or(1);
    bench("columns miss, fill 8 fields", N / 16, |i| {
        with_scratch(|s| {
            let pos = ChunkPos {
                x: i32::try_from(i % cycle).unwrap_or(0),
                z: 0,
            };
            let c = s
                .columns()
                .get_or_fill(owner, pos, 8, |c| c.field_mut(0).fill(1.0));
            f64::from(c.get(0, 5, 7))
        })
    });
    bench("scratch values(1024)", N, |i| {
        with_scratch(|s| {
            let v = s.values(1024);
            v[usize::try_from(i % 1024).unwrap_or(0)] += 1.0;
            v[0]
        })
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
