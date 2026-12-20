//! Cave life: what grows and gathers in caves (`docs/design/caves.md`, C18, C19, C23, C24).
//!
//! - **Pocket dressing** ([`DressingOptions`]): one pass over the floors, ceilings and walls of
//!   every cave below a chunk's ground: moss patches with drip puddles, clay and gravel beds,
//!   flowstone streaks of calcite, glow lichen speckles, tufts of pointed dripstone, cobweb
//!   corners in dry caves; hanging gardens of moss, cave vines and spore blossoms on the
//!   ceilings of lush caves; rimstone pools and dripstone curtains along ceiling cracks in
//!   dripstone caves; root ceilings of rooted dirt and hanging roots in shallow caves under
//!   forests. How much varies by region, with rich stretches and long bare ones.
//!
//! Vanilla blocks only, never ores or anything a cave biome does not grow: dressing replaces
//! only stone, deepslate and their blobs (granite, diorite, andesite, tuff) and fills air; it
//! keeps out of structures ([`soulgen_core::tree::STRUCTURE_MARGIN`]). Everything it places
//! hangs from or stands on rock, and water stays in closed basins one block deep.
//!
//! It runs in the populate step, after Vanilla's features (its lichen, dripstone and lush
//! vegetation are already there), and dresses each chunk's own columns, reading only blocks of
//! the area around it.

mod dressing;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use soulgen_config::Config;
use soulgen_core::block::Resolver;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::Hook;
use soulgen_core::seed::WorldSeed;

use crate::caves::{CavePlan, CavesConfig};

soulgen_config::options! {
    /// Pocket dressing: the small sights of every cave (moss and drip puddles, clay and gravel
    /// beds, flowstone, glow lichen, dripstone tufts, cobwebs, hanging gardens in lush caves,
    /// rimstone pools in dripstone caves, root ceilings under forests).
    pub struct DressingOptions {
        /// Whether caves get dressed at all.
        pub enabled: bool = true;
        /// How richly, `0..=3`: 1 gives a small sight about every 30–60 blocks of passage,
        /// 0 leaves Vanilla's caves bare. Regions vary around it.
        pub density: f64 = 1.0, 0.0..=3.0;
        /// Whether moss patches and rimstone get small pools of water, one block deep and
        /// closed on all sides.
        pub puddles: bool = true;
        /// Whether the ceilings of caves near the surface under forests turn to rooted dirt
        /// with hanging roots.
        pub root_ceilings: bool = true;
    }
}

/// The hook of cave life in the world of `config` and `model` with its cave `plan`, if
/// anything is on.
pub(crate) fn build(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
    plan: Arc<CavePlan>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    let caves = config
        .section::<CavesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    if !caves.enabled {
        return Ok(None);
    }
    dressing(&caves.dressing, seed, resolver, model, Some(plan))
}

/// The pocket dressing of `options` in the provinces of `plan`, if on.
fn dressing(
    options: &DressingOptions,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
    plan: Option<Arc<CavePlan>>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    if !options.enabled || options.density <= 0.0 {
        return Ok(None);
    }
    let seed = seed.derive("cave_dressing");
    let hook = dressing::Dressing::new(options, seed, resolver, model, plan)?;
    Ok(Some(Box::new(hook)))
}
