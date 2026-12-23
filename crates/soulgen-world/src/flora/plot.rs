//! Flat plots of one biome where trees grow without a server: for the tree tests, the tree
//! gallery of the render tool and the tree benchmark.

use std::collections::BTreeMap;

use soulgen_core::headless::{Names, OwnedChunk, populate};
use soulgen_core::object::Extent;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;

use super::{TreesConfig, build};

/// What lies under a plot's surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Grass on dirt on stone.
    Grass,
    /// Mud, under two blocks of water in the western half.
    Swamp,
    /// Grass over a lush cave (y 30..=44).
    LushCave,
}

/// Every species with a biome it is at home in and the ground of its plot.
pub const GALLERY: [(&str, &str, Ground); 12] = [
    ("oak", "forest", Ground::Grass),
    ("birch", "old_growth_birch_forest", Ground::Grass),
    ("spruce", "old_growth_spruce_taiga", Ground::Grass),
    ("jungle", "jungle", Ground::Grass),
    ("acacia", "savanna", Ground::Grass),
    ("dark_oak", "dark_forest", Ground::Grass),
    ("mangrove", "mangrove_swamp", Ground::Swamp),
    ("cherry", "cherry_grove", Ground::Grass),
    ("pale_oak", "pale_garden", Ground::Grass),
    ("azalea", "meadow", Ground::LushCave),
    ("poplar", "dappled_forest", Ground::Grass),
    ("huge_mushroom", "dark_forest", Ground::Grass),
];

/// The surface of a plot.
pub const SURFACE: i32 = 63;
/// The height of a plot's chunks, from y 0.
pub const HEIGHT: u32 = 128;

/// `size × size` chunks of one biome from chunk 0, 0 on, with the names of their ids.
#[derive(Debug)]
pub struct Plot {
    /// The names of the block and biome ids.
    pub names: Names,
    /// The chunks by position.
    pub chunks: BTreeMap<ChunkPos, OwnedChunk>,
    /// Chunks along each side.
    pub size: i32,
    /// The structure pieces standing on it: nothing grows into them.
    pub structures: Vec<Extent>,
}

impl Plot {
    /// A plot without trees.
    #[must_use]
    pub fn bare(size: i32, biome: &str, ground: Ground) -> Self {
        let names = Names::default();
        let mut chunks = BTreeMap::new();
        for z in 0..size {
            for x in 0..size {
                let pos = ChunkPos { x, z };
                chunks.insert(pos, chunk(&names, pos, (size, biome), ground));
            }
        }
        Self {
            names,
            chunks,
            size,
            structures: Vec::new(),
        }
    }

    /// A plot with the trees of `config` grown in its [inner](Self::inner) chunks.
    ///
    /// # Errors
    /// If the trees cannot be built for the plot's ids.
    pub fn new(
        config: &TreesConfig,
        seed: WorldSeed,
        (size, biome): (i32, &str),
        ground: Ground,
    ) -> soulgen_core::Result<Self> {
        let mut plot = Self::bare(size, biome, ground);
        let pipeline = plot.pipeline(config, seed)?;
        plot.populate(&pipeline, plot.inner());
        Ok(plot)
    }

    /// The chunks trees grow in: all but the outer ring, row by row.
    #[must_use]
    pub fn inner(&self) -> Vec<ChunkPos> {
        let inside = |v: i32| (1..self.size - 1).contains(&v);
        self.chunks
            .keys()
            .copied()
            .filter(|p| inside(p.x) && inside(p.z))
            .collect()
    }

    /// The pipeline growing the trees of `config` with the plot's ids.
    ///
    /// # Errors
    /// If the trees cannot be built for the plot's ids.
    pub fn pipeline(
        &self,
        config: &TreesConfig,
        seed: WorldSeed,
    ) -> soulgen_core::Result<Pipeline> {
        let mut pipeline = Pipeline::default();
        if let Some((hook, _)) = build(config, seed, &self.names, None, None)? {
            pipeline.add_hook(hook);
        }
        Ok(pipeline)
    }

    /// Runs the populate step of `pipeline` on the chunks of `order`, one after another.
    pub fn populate(&mut self, pipeline: &Pipeline, order: impl IntoIterator<Item = ChunkPos>) {
        for pos in order {
            populate(pipeline, &mut self.chunks, pos, &self.structures);
        }
    }
}

/// One flat chunk of a plot of `size` chunks.
fn chunk(names: &Names, pos: ChunkPos, (size, biome): (i32, &str), ground: Ground) -> OwnedChunk {
    let air = names.block_id("minecraft:air").0;
    let surface = names.biome_id(&format!("minecraft:{biome}")).0;
    let mut chunk = OwnedChunk::new(pos, 0, HEIGHT, air, surface);
    let west = pos.x < size / 2;
    for (i, block) in chunk.blocks.iter_mut().enumerate() {
        let state = match (ground, i32::try_from(i / 256).unwrap_or(i32::MAX)) {
            (_, y) if y > SURFACE => continue,
            (Ground::LushCave, 30..=44) => "minecraft:air",
            (Ground::Swamp, 62..) if west => "minecraft:water[level=0]",
            (Ground::Swamp, 58..) => "minecraft:mud",
            (_, SURFACE) => "minecraft:grass_block[snowy=false]",
            (_, 59..) => "minecraft:dirt",
            _ => "minecraft:stone",
        };
        *block = names.block_id(state).0;
    }
    if ground == Ground::LushCave {
        let lush = names.biome_id("minecraft:lush_caves").0;
        // Biome cells are 4 blocks high, 16 per layer: the cells below y 56.
        for b in chunk.biomes.iter_mut().take(14 * 16) {
            *b = lush;
        }
    }
    chunk
}
