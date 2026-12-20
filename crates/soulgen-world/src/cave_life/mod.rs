//! Cave life: what grows and gathers in caves (`docs/design/caves.md`, C17–C19, C23, C24).
//!
//! - **Cavern life** ([`caverns`]): giant mushrooms in mushroom caverns, dripstone columns and
//!   spikes in dripstone cathedrals, and their floors; lush gardens under the light shafts of
//!   every cavern ([`gardens`]).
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

mod caverns;
mod dressing;
mod gardens;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use soulgen_config::Config;
use soulgen_core::block::Resolver;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::Hook;
use soulgen_core::seed::WorldSeed;

use soulgen_core::object::Objects;

use self::caverns::Caverns;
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
        /// Whether lush gardens (moss lawns, azaleas leaning to the light, dripleaf, cave
        /// vines) grow under the light shafts of caverns.
        pub gardens: bool = true;
    }
}

/// The hooks of cave life in the world of `config` and `model` with its cave `plan`: the
/// caverns' life first, then the dressing of every cave.
pub(crate) fn build(
    config: &Config,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
    plan: Arc<CavePlan>,
) -> soulgen_core::Result<Vec<Box<dyn Hook>>> {
    let caves = config
        .section::<CavesConfig>()
        .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
    let mut hooks = Vec::new();
    if !caves.enabled {
        return Ok(hooks);
    }
    let caverns: Arc<dyn Caverns> = plan.clone();
    let kinds = [
        CavePlan::kind_index("mushroom_caverns"),
        CavePlan::kind_index("dripstone_cathedrals"),
        CavePlan::kind_index("root_cathedral").filter(|&k| plan.has_kind(k)),
    ];
    if plan.any() {
        hooks.push(life(
            caverns.clone(),
            model.clone(),
            resolver,
            (kinds, caves.dressing.gardens),
        )?);
    }
    let sources = Sources {
        provinces: Some(plan),
        cathedrals: kinds[1].map(|k| (caverns, k)),
    };
    hooks.extend(dressing(&caves.dressing, seed, resolver, model, sources)?);
    Ok(hooks)
}

/// The hook drawing the life of the mushroom caverns and dripstone cathedrals (`kinds`) of
/// `caverns`, and their gardens if they grow.
fn life(
    caverns: Arc<dyn Caverns>,
    model: Arc<dyn WorldModel>,
    resolver: &dyn Resolver,
    (kinds, gardens): ([Option<u16>; 3], bool),
) -> soulgen_core::Result<Box<dyn Hook>> {
    let life = caverns::Life::new(caverns, model.clone(), resolver, kinds, gardens)?;
    let mut spots = crate::flora::blocks::kinds(resolver)?;
    life.add_kinds(&mut spots);
    Ok(Box::new(Objects::new(vec![Box::new(life)], spots, model)))
}

/// What the dressing reads of the cave plan.
#[derive(Debug, Default)]
struct Sources {
    /// The plan whose provinces change the dressing.
    provinces: Option<Arc<CavePlan>>,
    /// The caverns and the kind of dripstone cathedrals, whose columns the dressing keeps
    /// off: they close air another chunk's dressing may read.
    cathedrals: Option<(Arc<dyn Caverns>, u16)>,
}

/// The pocket dressing of `options` with `sources`, if on.
fn dressing(
    options: &DressingOptions,
    seed: WorldSeed,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
    sources: Sources,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    if !options.enabled || options.density <= 0.0 {
        return Ok(None);
    }
    let seed = seed.derive("cave_dressing");
    let hook = dressing::Dressing::new(options, seed, resolver, model, sources)?;
    Ok(Some(Box::new(hook)))
}
