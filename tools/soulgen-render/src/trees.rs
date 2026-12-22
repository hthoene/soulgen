//! The `trees` command: a gallery of SoulGen's tree species, no world needed. Each species
//! grows alone on a flat plot of the biome it is most at home in and is drawn as an isometric
//! view, `DIR/trees-<species>.png`.

use std::path::Path;

use rustc_hash::FxHashMap;
use soulgen_anvil::SECTION_BLOCKS;
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;
use soulgen_world::flora::TreesConfig;
use soulgen_world::flora::plot::{GALLERY, Plot, SURFACE};

use crate::iso::{self, View};
use crate::world::{Area, ChunkIds, Id, Registry, Resolver, parallel};

/// Plots are `PLOT × PLOT` chunks; the inner ones grow trees and are drawn.
const PLOT: i32 = 6;

/// Renders every species with the trees configuration `config` and `seed` into `dir`.
pub(crate) fn render(
    config: &TreesConfig,
    seed: i64,
    zoom: usize,
    threads: usize,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let registry = Registry::default();
    let mut failed = Vec::new();
    let work = |(): &mut (), job: usize| {
        let (species, biome, ground) = GALLERY[job];
        let mut config = config.clone();
        config.only(species);
        let plot = Plot::new(&config, WorldSeed::new(seed), (PLOT, biome), ground)
            .map_err(|e| e.to_string())?;
        let size = (PLOT - 2) * 16;
        let area = Area {
            x0: 16,
            z0: 16,
            width: size.cast_unsigned(),
            depth: size.cast_unsigned(),
        };
        let chunks = resolve(&registry, &plot, area);
        let view = View {
            area,
            ymin: Some(SURFACE - 6),
            ymax: None,
            block: zoom,
            rotate: 0,
        };
        let out = dir.join(format!("trees-{species}.png"));
        iso::render_chunks(&registry, chunks, view, &out).map_err(|e| e.to_string())
    };
    parallel(
        GALLERY.len(),
        threads,
        || (),
        work,
        |job, result| {
            if let Err(e) = result {
                failed.push(format!("{}: {e}", GALLERY[job].0));
            }
        },
    );
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; ").into())
    }
}

/// The material ids of the plot's chunks in `area`, in the order of [`Area::chunks`] (row by
/// row, as the view expects them).
fn resolve(registry: &Registry, plot: &Plot, area: Area) -> Vec<ChunkIds> {
    let mut resolver = Resolver::new(registry);
    let mut ids: FxHashMap<(u32, u32), Id> = FxHashMap::default();
    let mut out = Vec::new();
    for (x, z) in area.chunks() {
        let pos = ChunkPos { x, z };
        let Some(chunk) = plot.chunks.get(&pos) else {
            continue;
        };
        let sections = chunk
            .blocks
            .chunks(SECTION_BLOCKS)
            .enumerate()
            .map(|(s, blocks)| {
                let mut section = Box::new([0; SECTION_BLOCKS]);
                for (i, (&block, slot)) in blocks.iter().zip(section.iter_mut()).enumerate() {
                    // Biome cells: 4 × 4 × 4 blocks, 16 per layer of a chunk.
                    let cell = s * 64 + i / 1024 * 16 + i / 64 % 4 * 4 + i % 16 / 4;
                    let biome = chunk.biomes[cell];
                    *slot = *ids.entry((block, biome)).or_insert_with(|| {
                        let state = plot.names.block_name(block).unwrap_or_default();
                        let biome = plot.names.biome_name(biome).unwrap_or_default();
                        let name = state.split('[').next().unwrap_or_default();
                        resolver.resolve(name, state.contains("waterlogged=true"), &biome)
                    });
                }
                section
            })
            .collect();
        out.push(ChunkIds {
            full: true,
            pos: (pos.x, pos.z),
            sections: Some((0, sections)),
        });
    }
    out
}
