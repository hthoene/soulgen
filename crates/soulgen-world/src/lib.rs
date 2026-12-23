//! SoulGen's built-in generation modules and the pipeline they form for a world.
//!
//! Each module owns one concern and is configured by its own section of the configuration
//! (`docs/ARCHITECTURE.md`, "Modules and extension"). Modules build on each other only in this order:
//! [`continents`] → [`climate`] → [`hydrology`] → [`landforms`] → [`sites`] → [`wonders`] → [`caves`] →
//! [`terrain`] → [`surface`] → [`nature`] → [`flora`] → `crystals` → `geothermal`; [`tuning`]
//! adjusts the built-in features, [`spawn`] picks where a new world's spawn search starts, [`fantasy`] is the dial
//! of every fantasy element. [`model`] composes the
//! first ones into the world model's 2D fields, which tools sample without a server.
//! [`config::schema`] lists the modules' configuration sections.

#![forbid(unsafe_code)]

pub mod cave_life;
mod cave_needles;
mod cave_water;
mod cave_wonders;
pub mod caves;
pub mod climate;
pub mod config;
pub mod continents;
mod crystals;
pub mod depth;
pub mod fantasy;
pub mod flora;
mod geothermal;
pub mod hydrology;
pub mod landforms;
pub mod model;
pub mod nature;
pub mod sites;
pub mod spawn;
pub mod surface;
pub mod terrain;
pub mod tuning;
pub mod wonders;

use std::sync::Arc;

use soulgen_config::Config;
use soulgen_core::block::Resolver;
use soulgen_core::field::WorldModel;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::scratch::ColumnOwner;
use soulgen_core::seed::WorldSeed;
use soulgen_core::tree::{Clearings, Disc};

/// The pipeline of a world: the world model's terrain and climate as density functions, the
/// hooks that fill rivers and lakes with water and paint the surface, the natural features, the
/// trees, which switch Vanilla's off through feature rules, the giant trees and mushrooms, the
/// crystal fields, glowing lakes and grottos of the wonders, the plants of the surface's patches,
/// the hot springs, sinter terraces and vents,
/// the ores' feature rules and its spawn finder. Trees and natural features keep off the wonders'
/// footprints, the spawn keeps away from them.
pub fn build(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
) -> soulgen_core::Result<Pipeline> {
    let spawn = config
        .section::<spawn::SpawnConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let surface = config
        .section::<surface::SurfaceConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let wonders_config = config
        .section::<wonders::WondersConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let (model, wonders) = world_model(config, seed)?;
    let fantasy = config
        .section::<fantasy::FantasyConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let wonders = wonders.any().then(|| Arc::new(wonders));
    let footprints = wonders.clone().map(|w| w as Arc<dyn Clearings>);
    let owner = ColumnOwner::unique();
    let mut pipeline = Pipeline::default();
    for density in terrain::densities(&model, owner) {
        pipeline.add_density(density);
    }
    if let Some(faces) = terrain::Faces::new(config, &model, owner, seed, resolver)? {
        pipeline.add_hook(Box::new(faces));
    }
    let water = terrain::WaterHook::new(&model, owner, resolver)?;
    let seal = terrain::WaterSeal::new(&water);
    pipeline.add_hook(Box::new(water));
    pipeline.add_hook(Box::new(seal));
    if let Some(falls) = wonders::IslandFalls::new(&model, resolver)? {
        pipeline.add_hook(Box::new(falls));
    }
    if wonders_config.waterfall_caves {
        pipeline.add_hook(Box::new(wonders::FallCaves::new(&model, resolver)?));
    }
    let patches =
        surface::Patches::new(&surface.patches, seed, resolver, model.sea_level())?.map(Arc::new);
    let materials = surface::Materials::new(
        surface.materials.clone(),
        fantasy.factor(),
        seed,
        resolver,
        wonders.clone(),
        model.sea_level(),
    )?;
    pipeline.add_hook(Box::new(
        surface::SurfaceHook::new(&model, owner, surface, seed, resolver, patches.clone())?
            .with_materials(materials),
    ));
    if let Some(hook) = wonders::ShapedBlocks::new(&model, resolver)? {
        pipeline.add_hook(Box::new(hook));
    }
    let nature = config
        .section::<nature::NatureConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let (hook, rocks) = nature::build(&nature, seed, resolver, model.clone(), footprints.clone())?;
    if let Some(hook) = hook {
        pipeline.add_hook(hook);
    }
    let clearings = match (footprints, rocks) {
        (Some(a), Some(b)) => Some(Arc::new(Joined([a, b])) as Arc<dyn Clearings>),
        (a, b) => a.or(b),
    };
    let woods = trees(
        config,
        seed,
        resolver,
        clearings,
        (&model, wonders.as_ref()),
        &mut pipeline,
    )?;
    if let Some(hook) = crystals::build(wonders.as_ref(), resolver, model.clone())? {
        pipeline.add_hook(hook);
    }
    if let Some(patches) = patches {
        pipeline.add_hook(Box::new(flora::PatchPlants::new(patches, seed, resolver)?));
    }
    if let Some(hook) =
        geothermal::build(wonders.as_ref(), &wonders_config, resolver, model.clone())?
    {
        pipeline.add_hook(hook);
    }
    let caves = caves(config, seed, resolver, &model, &mut pipeline)?;
    let plan = caves.as_ref().map(|c| c.plan());
    tuning::add_feature_rules(config, seed, &model, plan, &mut pipeline)?;
    pipeline.set_spawn(Box::new(spawn::ModelSpawn::new(
        model, spawn, wonders, caves, woods,
    )));
    Ok(pipeline)
}

/// Adds `config`'s trees, which keep off `clearings`, and the giant trees among the wonders to
/// `pipeline` and switches off Vanilla's; what is known of the trees before they grow.
fn trees(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    clearings: Option<Arc<dyn Clearings>>,
    (model, wonders): (&Arc<model::Model>, Option<&Arc<wonders::Wonders>>),
    pipeline: &mut Pipeline,
) -> soulgen_core::Result<Option<flora::Woods>> {
    let trees = config
        .section::<flora::TreesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let mut woods = None;
    if let Some((hook, planned)) =
        flora::build(&trees, seed, resolver, clearings, Some(model.clone()))?
    {
        pipeline.add_hook(hook);
        woods = Some(planned);
        if !trees.vanilla {
            for feature in flora::VANILLA_TREES {
                pipeline.add_feature_rule(feature, 0.0);
            }
        }
        if trees.thickets.enabled {
            for feature in flora::VANILLA_BAMBOO {
                pipeline.add_feature_rule(feature, 0.0);
            }
        }
    }
    if trees.enabled
        && let Some(hook) = flora::giants::build(wonders, resolver, model.clone())?
    {
        pipeline.add_hook(hook);
    }
    Ok(woods)
}

/// The world model of `config` and `seed` with the sculpts of its wonders, and the wonders on
/// it.
pub fn world_model(
    config: &Config,
    seed: WorldSeed,
) -> soulgen_core::Result<(Arc<model::Model>, wonders::Wonders)> {
    let options = config
        .section::<wonders::WondersConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let fantasy = config
        .section::<fantasy::FantasyConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let model = model::Model::new(config, seed)?;
    let siting = Arc::new(
        wonders::Siting::new(&options, &fantasy, seed).with_shaped(model.shaped().cloned()),
    );
    let model = Arc::new(model.with_sculpts(wonders::sculpts(&siting, &options, seed)));
    let wonders = wonders::Wonders::on(siting, model.clone());
    Ok((model, wonders))
}

/// The cave plan of `config` and `seed` in the Overworld.
pub fn cave_plan(config: &Config, seed: WorldSeed) -> soulgen_core::Result<caves::CavePlan> {
    let options = config
        .section::<caves::CavesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let fantasy = config
        .section::<fantasy::FantasyConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let depths = options.depths(model::MIN_Y, model::SEA_LEVEL);
    let plan = caves::CavePlan::new(&options, &fantasy, seed, depths);
    let trees = config
        .section::<flora::TreesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    if !trees.enabled {
        return Ok(plan);
    }
    let wonders = config
        .section::<wonders::WondersConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    // The world trees stand on the legendary grid, which the shaped wonders leave alone.
    let siting = wonders::Siting::new(&wonders, &fantasy, seed);
    Ok(plan.with_world_trees(Arc::new(siting)))
}

/// The cave plan of `config` and `seed` on `model`, if any cavern can lie in its world, its
/// caverns and the ravines carved through `pipeline`'s densities and the cleanup of rock needles, its cave
/// walls, water, life and wonders added as hooks; then the guard that hides a share of the ore
/// the caves lay bare (it runs after every hook before it), and last the seal keeping every
/// water from spilling.
fn caves(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: &Arc<model::Model>,
    pipeline: &mut Pipeline,
) -> soulgen_core::Result<Option<Arc<caves::Caves>>> {
    if let Some(character) = model.cave_character() {
        for (carver, scale) in character.ground().carver_rules() {
            pipeline.add_carver_rule(carver, scale);
        }
    }
    pipeline.add_hook(Box::new(cave_needles::CaveNeedles::new(resolver)?));
    if let Some(hook) = caves::CaveLinings::new(model, seed, resolver)? {
        pipeline.add_hook(Box::new(hook));
    }
    let options = config
        .section::<caves::CavesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let fantasy = config
        .section::<fantasy::FantasyConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let plan = Arc::new(cave_plan(config, seed)?);
    if let Some(hook) = cave_water::build(
        plan.clone(),
        seed.derive("caves.water"),
        resolver,
        model.clone(),
    )? {
        pipeline.add_hook(hook);
    }
    for hook in cave_life::build(config, seed, resolver, model.clone(), plan.clone())? {
        pipeline.add_hook(hook);
    }
    if let Some(hook) = cave_wonders::build(
        plan.clone(),
        options.hide_exposed_diamonds,
        fantasy.factor() > 0.0,
        seed.derive("caves.wonders"),
        resolver,
        model.clone(),
    )? {
        pipeline.add_hook(hook);
    }
    tuning::add_exposure_guard(config, seed, resolver, pipeline)?;
    let caves = plan
        .any()
        .then(|| Arc::new(caves::Caves::on(plan, model.clone())));
    let ravines = (options.enabled && options.ground.ravine_relief > 0.0)
        .then(|| caves::Ravines::new(options.ground.ravine_relief, seed));
    for density in caves::densities(caves.as_ref(), ravines.map(Arc::new).as_ref()) {
        pipeline.add_density(density);
    }
    // Last of all hooks: no water spills, whatever placed it.
    pipeline.add_hook(Box::new(cave_water::SpillSeal::new(resolver)?));
    Ok(caves)
}

/// The clearings of two sources: the wonders' footprints first, then the rock features.
#[derive(Debug)]
struct Joined([Arc<dyn Clearings>; 2]);

impl Clearings for Joined {
    fn discs(&self, area: [i32; 4], out: &mut [Disc]) -> usize {
        let mut n = 0;
        for clearings in &self.0 {
            if let Some(rest) = out.get_mut(n..) {
                n += clearings.discs(area, rest);
            }
        }
        n
    }
}

/// A noise value or block count as stored in fields (`f32`): fields need no more precision.
#[expect(
    clippy::cast_possible_truncation,
    reason = "field values are small; f32 precision is what fields store"
)]
fn to_f32(v: f64) -> f32 {
    v as f32
}

/// A block coordinate as a field value (exact: heights stay far below 2^24).
#[expect(
    clippy::cast_precision_loss,
    reason = "heights and levels stay far below 2^24"
)]
fn as_f32(v: i32) -> f32 {
    v as f32
}
