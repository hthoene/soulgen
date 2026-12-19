//! Micro benchmark of the trees in the populate step, in microseconds per chunk (release
//! profile): `cargo bench -p soulgen-world`. Each line populates the inner chunks of fresh
//! flat plots of one biome, with and without trees, and prints the best time of each: the
//! headless 3×3 area copy alone, and what the trees add to it.

use std::collections::BTreeMap;
use std::time::Instant;

use soulgen_core::headless::{OwnedChunk, populate};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;
use soulgen_world::flora::TreesConfig;
use soulgen_world::flora::plot::{Ground, Plot};

const SIZE: i32 = 8;
const ROUNDS: usize = 12;

fn main() {
    let config = TreesConfig::default();
    println!("{:<26} {:>10} {:>10}", "", "copy µs", "trees µs");
    for (biome, ground) in [
        ("plains", Ground::Grass),
        ("forest", Ground::Grass),
        ("birch_forest", Ground::Grass),
        ("dark_forest", Ground::Grass),
        ("old_growth_spruce_taiga", Ground::Grass),
        ("jungle", Ground::Grass),
        ("mangrove_swamp", Ground::Swamp),
        ("pale_garden", Ground::Grass),
    ] {
        let bare = Plot::bare(SIZE, biome, ground);
        let trees = bare
            .pipeline(&config, WorldSeed::new(1))
            .unwrap_or_default();
        let empty = Pipeline::default();
        let inner = bare.inner();
        let (mut copy, mut grown) = (f64::INFINITY, f64::INFINITY);
        for _ in 0..ROUNDS {
            copy = copy.min(run(&empty, &bare.chunks, &inner));
            grown = grown.min(run(&trees, &bare.chunks, &inner));
        }
        println!("{biome:<26} {copy:>10.1} {:>10.1}", grown - copy);
    }
}

/// Populates a copy of `chunks` at `inner` and returns the time per chunk in microseconds.
fn run(pipeline: &Pipeline, chunks: &BTreeMap<ChunkPos, OwnedChunk>, inner: &[ChunkPos]) -> f64 {
    let mut plot = chunks.clone();
    let start = Instant::now();
    for &pos in inner {
        populate(pipeline, &mut plot, pos);
    }
    start.elapsed().as_secs_f64() * 1e6 / f64::from(u32::try_from(inner.len()).unwrap_or(1))
}
