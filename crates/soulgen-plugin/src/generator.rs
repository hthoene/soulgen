//! The generator of one world: SoulGen's pipeline behind Soulshale's `ChunkGenerator`.

use std::cell::RefCell;
use std::path::Path;

use soulgen_config::{Config, ConfigError, pin};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::Step;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;
use soulshale_plugin::abi::slots::{GenStepMask, gen_step};
use soulshale_plugin::prelude::*;
use soulshale_plugin::slots::{ChunkGenerator, GenChunkView, GenWorldView};

use crate::resolve::HostResolver;

/// The built-in parts that always run: SoulGen shapes them, it does not replace them
/// (`docs/ARCHITECTURE.md`, "Who does what").
const BUILT_IN: u32 = gen_step::BIOMES
    | gen_step::NOISE
    | gen_step::SURFACE
    | gen_step::CAVES
    | gen_step::DECORATIONS
    | gen_step::STRUCTURES
    | gen_step::MOBS;

/// The step flag of each hook step.
const STEPS: [(Step, u32); 3] = [
    (Step::Noise, gen_step::NOISE),
    (Step::Surface, gen_step::SURFACE),
    (Step::Populate, gen_step::POPULATE),
];

thread_local! {
    /// The biome cells of the chunk in hand: the SDK lends blocks and biomes one at a time,
    /// so biomes are copied here, reused across calls.
    static BIOMES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// SoulGen's generator for one world.
#[derive(Debug)]
struct SoulGenGenerator {
    pipeline: Pipeline,
}

/// Creates the generator of a world (`plugin:soulgen[:<preset>]`); `dir` is the plugin's folder.
pub(crate) fn create(dir: &Path, world: &GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> {
    let config = world_config(dir, world).map_err(|e| {
        Error::msg(format!(
            "SoulGen cannot generate {}: invalid configuration: {e}",
            world.name()
        ))
    })?;
    let resolver = HostResolver {
        biomes: world.biomes(),
    };
    let pipeline = soulgen_world::build(&config, WorldSeed::new(world.seed()), &resolver)
        .map_err(|e| Error::msg(format!("SoulGen cannot generate {}: {e}", world.name())))?;
    Ok(Box::new(SoulGenGenerator { pipeline }))
}

/// The world's pinned configuration, or its preset's (`plugin:soulgen:<preset>`), pinned now.
fn world_config(dir: &Path, world: &GenWorldView<'_>) -> Result<Config, ConfigError> {
    pin::world_config(
        &soulgen_world::config::schema(),
        dir,
        world.name(),
        world.generator_id(),
    )
}

impl ChunkGenerator for SoulGenGenerator {
    fn steps(&self) -> GenStepMask {
        let plugin = STEPS
            .iter()
            .filter(|(step, _)| self.pipeline.has_step(*step))
            .fold(0, |mask, (_, flag)| mask | flag);
        GenStepMask {
            size: soulshale_plugin::record_size::<GenStepMask>(),
            built_in: BUILT_IN,
            plugin,
        }
    }

    fn feature_rules(&self) -> Vec<(String, f32)> {
        self.pipeline
            .feature_rules()
            .iter()
            .map(|rule| (rule.feature.clone(), rule.scale))
            .collect()
    }

    fn step(&self, step: u32, chunks: &mut [GenChunkView<'_>]) -> Result<()> {
        let Some(&(step, _)) = STEPS.iter().find(|(_, flag)| *flag == step) else {
            return Ok(());
        };
        BIOMES.with_borrow_mut(|biomes| {
            for view in chunks.iter_mut() {
                biomes.clear();
                biomes.extend_from_slice(view.biomes());
                let mut chunk = ChunkData {
                    pos: ChunkPos {
                        x: view.x(),
                        z: view.z(),
                    },
                    radius: view.radius(),
                    min_y: view.min_y(),
                    height: view.height(),
                    blocks: view.blocks(),
                    biomes,
                };
                self.pipeline.run(step, &mut chunk);
            }
        });
        Ok(())
    }
}
