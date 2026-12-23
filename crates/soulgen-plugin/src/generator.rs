//! The generator of one world: SoulGen's pipeline behind Soulshale's `ChunkGenerator`, and its
//! density functions behind the density function types the plugin registers.

use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use soulgen_config::{Config, ConfigError, pin};
use soulgen_core::chunk::ChunkData;
use soulgen_core::density::Grid;
use soulgen_core::hook::Step;
use soulgen_core::object::Extent;
use soulgen_core::pipeline::{FeatureRule, Pipeline};
use soulgen_core::pos::ChunkPos;
use soulgen_core::seed::WorldSeed;
use soulshale_plugin::BlockPos;
use soulshale_plugin::abi::slots::{GenStepMask, gen_step};
use soulshale_plugin::prelude::*;
use soulshale_plugin::slots::{
    ChunkGenerator, Density, DensityFunction, DensityGrid, GenChunkView, GenWorldView,
};

use crate::dimension::{self, Dimension, Input, Source};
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

/// A thread's buffers for [`SoulGenGenerator::step`], reused across calls: the positions a hook
/// marked for post-processing (SoulGen's and the host's form) and the structure boxes of a
/// chunk.
type Buffers = (Vec<[i32; 3]>, Vec<BlockPos>, Vec<Extent>);

thread_local! {
    static BUFFERS: RefCell<Buffers> = const { RefCell::new((Vec::new(), Vec::new(), Vec::new())) };
}

/// The worlds whose generator exists, by (world, dimension): the density functions of a world
/// are created after its generator and share its pipeline.
static WORLDS: Mutex<Vec<(String, String, Weak<World>)>> = Mutex::new(Vec::new());

/// What SoulGen generates for one world's dimension.
#[derive(Debug)]
struct World {
    dimension: &'static Dimension,
    pipeline: Pipeline,
    /// The effective configuration as text: all the pipeline depends on besides SoulGen's code
    /// and what the server passes. Soulshale keeps the stronghold positions for it.
    settings: String,
}

/// SoulGen's generator for one world.
#[derive(Debug)]
struct SoulGenGenerator {
    world: Arc<World>,
}

/// Creates the generator of a world (`plugin:soulgen[:<preset>]`); `dir` is the plugin's folder.
/// An unsupported dimension or an invalid configuration refuses the world.
pub(crate) fn create(dir: &Path, world: &GenWorldView<'_>) -> Result<Box<dyn ChunkGenerator>> {
    let refuse = |why: String| {
        Error::msg(format!(
            "SoulGen cannot generate {} ({}): {why}",
            world.name(),
            world.dimension()
        ))
    };
    let dimension = dimension::find(world.dimension()).ok_or_else(|| {
        refuse(format!(
            "it generates only {} so far",
            dimension::DIMENSIONS
                .iter()
                .map(|d| d.key)
                .collect::<Vec<_>>()
                .join(", ")
        ))
    })?;
    let config = world_config(dir, dimension, world)
        .map_err(|e| refuse(format!("invalid configuration: {e}")))?;
    let resolver = HostResolver {
        biomes: world.biomes(),
    };
    let pipeline = (dimension.build)(&config, WorldSeed::new(world.seed()), &resolver)
        .map_err(|e| refuse(e.to_string()))?;
    let shared = Arc::new(World {
        dimension,
        pipeline,
        settings: config.to_toml(),
    });
    let mut worlds = WORLDS.lock().unwrap_or_else(PoisonError::into_inner);
    worlds.retain(|(name, dim, w)| {
        w.strong_count() > 0 && !(name == world.name() && dim == world.dimension())
    });
    worlds.push((
        world.name().to_owned(),
        world.dimension().to_owned(),
        Arc::downgrade(&shared),
    ));
    Ok(Box::new(SoulGenGenerator { world: shared }))
}

/// The world's pinned configuration, or its preset's (`plugin:soulgen:<preset>`), pinned now,
/// in the dimension's folder.
fn world_config(
    dir: &Path,
    dimension: &Dimension,
    world: &GenWorldView<'_>,
) -> Result<Config, ConfigError> {
    pin::world_config(
        &(dimension.schema)(),
        &dir.join(dimension.folder),
        world.name(),
        world.generator_id(),
    )
}

/// Creates the instance of density function type `input` of `dimension` for a world whose
/// generator is SoulGen's.
pub(crate) fn create_density(
    dimension: &'static Dimension,
    input: &'static Input,
    world: &GenWorldView<'_>,
) -> Result<Density> {
    let shared = WORLDS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(name, dim, _)| name == world.name() && dim == world.dimension())
        .and_then(|(_, _, w)| w.upgrade())
        .filter(|w| w.dimension.key == dimension.key)
        .ok_or_else(|| {
            Error::msg(format!(
                "density function soulgen:{} needs SoulGen's generator in {} ({})",
                dimension.type_name(input),
                world.name(),
                world.dimension()
            ))
        })?;
    let (function, min, max, columns) = match input.source {
        Source::Constant(value) => (Sampler::Constant(value), value, value, true),
        Source::Role { role, scale, add } => {
            // A replaced role takes the first density of it; a wrapped role chains all of
            // them in the pipeline's order, each wrapping the one before.
            let densities = shared.pipeline.densities();
            let mut indices: Vec<usize> = (0..densities.len())
                .filter(|&i| densities[i].role() == role)
                .collect();
            if !role.wraps() {
                indices.truncate(1);
            }
            let (mut lo, mut hi, mut columns) = (f32::INFINITY, f32::NEG_INFINITY, true);
            for &i in &indices {
                let (l, h) = densities[i].bounds();
                (lo, hi) = (lo.min(l), hi.max(h));
                columns &= !densities[i].depends_on_y();
            }
            if indices.is_empty() {
                return Err(Error::msg(format!(
                    "SoulGen has no {role:?} density function"
                )));
            }
            let (a, b) = (lo * scale + add, hi * scale + add);
            let sampler = Sampler::Pipeline {
                world: Arc::clone(&shared),
                indices,
                scale,
                add,
            };
            (sampler, a.min(b), a.max(b), columns)
        }
    };
    let mut density = Density::new(function, min, max);
    // Empty only if the configuration could not be written as text: then nothing is kept.
    if !shared.settings.is_empty() {
        density = density.keyed(&shared.settings);
    }
    if let Source::Role { role, .. } = input.source
        && role.wraps()
    {
        density = density.wrapping();
    }
    Ok(if columns { density.columns() } else { density })
}

/// A density function instance of one world.
#[derive(Debug)]
enum Sampler {
    Constant(f32),
    Pipeline {
        world: Arc<World>,
        /// The pipeline's densities sampled one after the other (wrapped roles: each reads
        /// the one before's values).
        indices: Vec<usize>,
        scale: f32,
        add: f32,
    },
}

impl DensityFunction for Sampler {
    fn sample(&self, grid: &DensityGrid, out: &mut [f32]) -> Result<()> {
        match self {
            Sampler::Constant(value) => out.fill(*value),
            Sampler::Pipeline {
                world,
                indices,
                scale,
                add,
            } => {
                let grid = Grid {
                    min: grid.min,
                    step: grid.step,
                    count: grid.count,
                };
                for &index in indices {
                    if let Some(density) = world.pipeline.densities().get(index) {
                        density.sample(&grid, out);
                    }
                }
                #[expect(clippy::float_cmp, reason = "skips the identity exactly")]
                if *scale != 1.0 || *add != 0.0 {
                    for v in out.iter_mut() {
                        *v = *v * *scale + *add;
                    }
                }
            }
        }
        Ok(())
    }
}

impl SoulGenGenerator {
    /// The feature rules before the first regional one, and the rest: Soulshale applies
    /// regional rules after the others, so the split keeps the pipeline's order.
    fn split_feature_rules(&self) -> (&[FeatureRule], &[FeatureRule]) {
        let rules = self.world.pipeline.feature_rules();
        let first = rules
            .iter()
            .position(|rule| rule.factor.is_some())
            .unwrap_or(rules.len());
        rules.split_at(first)
    }

    /// The number of per-chunk factors the pipeline computes.
    fn factor_count(&self) -> u32 {
        self.world
            .pipeline
            .feature_factors()
            .map_or(0, |f| u32::try_from(f.count()).unwrap_or(u32::MAX))
    }
}

impl ChunkGenerator for SoulGenGenerator {
    fn steps(&self) -> GenStepMask {
        let plugin = STEPS
            .iter()
            .filter(|(step, _)| self.world.pipeline.has_step(*step))
            .fold(0, |mask, (_, flag)| mask | flag);
        GenStepMask {
            size: soulshale_plugin::record_size::<GenStepMask>(),
            built_in: BUILT_IN,
            plugin,
        }
    }

    /// The dimension's inputs, but a wrapped role only where the pipeline has it: elsewhere
    /// the host keeps its function untouched (and at no cost).
    fn densities(&self) -> Vec<(String, String)> {
        let dimension = self.world.dimension;
        let pipeline = &self.world.pipeline;
        dimension
            .inputs
            .iter()
            .filter(|input| match input.source {
                Source::Role { role, .. } if role.wraps() => {
                    pipeline.densities().iter().any(|d| d.role() == role)
                }
                _ => true,
            })
            .map(|input| {
                (
                    input.target.to_owned(),
                    format!("soulgen:{}", dimension.type_name(input)),
                )
            })
            .collect()
    }

    fn feature_rules(&self) -> Vec<(String, f32)> {
        let (fixed, _) = self.split_feature_rules();
        fixed
            .iter()
            .map(|rule| (rule.feature.clone(), rule.scale))
            .collect()
    }

    fn carver_rules(&self) -> Vec<(String, f32, Option<u32>)> {
        self.world
            .pipeline
            .carver_rules()
            .iter()
            .map(|(carver, scale)| (carver.clone(), *scale, None))
            .collect()
    }

    fn spawn(&self) -> Option<BlockPos> {
        self.world
            .pipeline
            .spawn()
            .map(|[x, y, z]| BlockPos { x, y, z })
    }

    /// The rules from the first regional one on, keeping their order: one without a factor
    /// gets the constant factor after the model's ([`Self::feature_factors`] leaves it at 1).
    fn regional_feature_rules(&self) -> Vec<(String, f32, u32)> {
        let (_, regional) = self.split_feature_rules();
        let constant = self.factor_count();
        regional
            .iter()
            .map(|rule| {
                let factor = rule.factor.unwrap_or(constant);
                (rule.feature.clone(), rule.scale, factor)
            })
            .collect()
    }

    fn feature_factors(&self, chunk_x: i32, chunk_z: i32, out: &mut [f32]) -> Result<()> {
        if let Some(factors) = self.world.pipeline.feature_factors() {
            let count = factors.count().min(out.len());
            factors.factors(
                ChunkPos {
                    x: chunk_x,
                    z: chunk_z,
                },
                &mut out[..count],
            );
        }
        Ok(())
    }

    fn step(&self, step: u32, chunks: &mut [GenChunkView<'_>]) -> Result<()> {
        let Some(&(step, _)) = STEPS.iter().find(|(_, flag)| *flag == step) else {
            return Ok(());
        };
        BUFFERS.with_borrow_mut(|(marks, positions, structures)| {
            for view in chunks.iter_mut() {
                marks.clear();
                let pos = ChunkPos {
                    x: view.x(),
                    z: view.z(),
                };
                let (radius, min_y, height) = (view.radius(), view.min_y(), view.height());
                structures.clear();
                structures.extend(view.structures().iter().map(|b| Extent {
                    min: [b.min.x, b.min.y, b.min.z],
                    max: [b.max.x, b.max.y, b.max.z],
                }));
                let (blocks, biomes) = view.parts();
                let mut chunk = ChunkData {
                    pos,
                    radius,
                    min_y,
                    height,
                    blocks,
                    biomes,
                    marks,
                    structures,
                };
                self.world.pipeline.run(step, &mut chunk);
                if !marks.is_empty() {
                    positions.clear();
                    positions.extend(marks.iter().map(|&[x, y, z]| BlockPos { x, y, z }));
                    // Only a host without marks refuses them: the blocks stay as written.
                    let _ = view.mark_post_processing(positions);
                }
            }
        });
        Ok(())
    }
}
