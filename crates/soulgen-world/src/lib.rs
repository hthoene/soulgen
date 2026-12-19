//! SoulGen's built-in generation modules and the pipeline they form for a world.
//!
//! Each module owns one concern and is configured by its own section of the configuration
//! (`docs/ARCHITECTURE.md`, "Modules and extension"). Modules build on each other only in this order:
//! [`continents`] → [`climate`] → [`hydrology`] → [`landform`] → [`terrain`] → [`surface`] →
//! [`flora`]; [`tuning`] adjusts the built-in features.

#![forbid(unsafe_code)]

pub mod climate;
pub mod continents;
pub mod flora;
pub mod hydrology;
pub mod landform;
pub mod surface;
pub mod terrain;
pub mod tuning;

use soulgen_config::Config;
use soulgen_core::block::Resolver;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::seed::WorldSeed;

/// The pipeline of a world. Without modules yet it is empty: the world is Soulshale's
/// built-in generation.
pub fn build(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
) -> soulgen_core::Result<Pipeline> {
    let _ = (config, seed, resolver);
    Ok(Pipeline::default())
}
