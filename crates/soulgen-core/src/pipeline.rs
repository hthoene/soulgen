//! The pipeline of one world: its density functions, hooks, feature rules and spawn finder.
//! Built once when the world is created, immutable afterwards and shared by every generation
//! thread.

use std::fmt;

use crate::chunk::ChunkData;
use crate::density::Density;
use crate::hook::{Hook, Step};
use crate::pos::ChunkPos;

/// Chooses where a new world's spawn search starts.
pub trait SpawnFinder: Send + Sync + fmt::Debug {
    /// The block `[x, y, z]` on the ground the server's spawn search starts at, `None` when
    /// none fits; the server then searches from its own origin.
    fn find(&self) -> Option<[i32; 3]>;
}

/// What SoulGen generates for one world.
#[derive(Debug, Default)]
pub struct Pipeline {
    densities: Vec<Box<dyn Density>>,
    hooks: Vec<Box<dyn Hook>>,
    feature_rules: Vec<FeatureRule>,
    spawn: Option<Box<dyn SpawnFinder>>,
    feature_factors: Option<Box<dyn FeatureFactors>>,
    carver_rules: Vec<(String, f32)>,
}

/// How often the host's built-in features step places a placed feature compared to Vanilla.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureRule {
    /// A placed feature key (`minecraft:ore_diamond`) or `#` and a tag of them.
    pub feature: String,
    /// 0 skips the feature, 1 keeps Vanilla's placements, 0.5 places each with probability
    /// one half; at most 64.
    pub scale: f32,
    /// The index of the per-chunk factor ([`FeatureFactors`]) the scale is multiplied by in
    /// each decorated chunk; `None`: the scale holds everywhere.
    pub factor: Option<u32>,
}

/// Per-chunk factors of feature rules ([`FeatureRule::factor`]): how much richer or poorer in
/// some features a region is. Called from many threads at once, once per decorated chunk.
pub trait FeatureFactors: Send + Sync + fmt::Debug {
    /// The number of factors (at most 63).
    fn count(&self) -> usize;
    /// Writes the factors for decorating `chunk` to `out` ([`Self::count`] entries); each a
    /// pure function of the chunk.
    fn factors(&self, chunk: ChunkPos, out: &mut [f32]);
}

impl Pipeline {
    /// Adds a density function. Of a replaced role the first one added counts; the ones of a
    /// wrapped role all count, each wrapping the values of those added before it.
    pub fn add_density(&mut self, density: Box<dyn Density>) {
        self.densities.push(density);
    }

    /// Adds a hook; hooks of a step run in the order they were added.
    pub fn add_hook(&mut self, hook: Box<dyn Hook>) {
        self.hooks.push(hook);
    }

    /// Adds a feature rule; a later rule overrides an earlier one for the features both name.
    pub fn add_feature_rule(&mut self, feature: impl Into<String>, scale: f32) {
        self.feature_rules.push(FeatureRule {
            feature: feature.into(),
            scale,
            factor: None,
        });
    }

    /// Adds a feature rule whose scale is multiplied by per-chunk factor `factor`
    /// ([`Self::set_feature_factors`]).
    pub fn add_regional_feature_rule(
        &mut self,
        feature: impl Into<String>,
        scale: f32,
        factor: u32,
    ) {
        self.feature_rules.push(FeatureRule {
            feature: feature.into(),
            scale,
            factor: Some(factor),
        });
    }

    /// The feature rules, in the order they were added.
    pub fn feature_rules(&self) -> &[FeatureRule] {
        &self.feature_rules
    }

    /// Starts the host's carver `carver` (`minecraft:cave`, or `#` and a tag) `scale` times as
    /// often as Vanilla (0 never); a later rule overrides an earlier one.
    pub fn add_carver_rule(&mut self, carver: impl Into<String>, scale: f32) {
        self.carver_rules.push((carver.into(), scale));
    }

    /// The carver rules, in the order they were added.
    pub fn carver_rules(&self) -> &[(String, f32)] {
        &self.carver_rules
    }

    /// Sets the spawn finder.
    pub fn set_spawn(&mut self, spawn: Box<dyn SpawnFinder>) {
        self.spawn = Some(spawn);
    }

    /// Where a new world's spawn search starts ([`SpawnFinder::find`]); `None` without a
    /// spawn finder or when it finds no place.
    pub fn spawn(&self) -> Option<[i32; 3]> {
        self.spawn.as_ref().and_then(|s| s.find())
    }

    /// Sets what computes the per-chunk factors of the regional feature rules.
    pub fn set_feature_factors(&mut self, factors: Box<dyn FeatureFactors>) {
        self.feature_factors = Some(factors);
    }

    /// What computes the per-chunk factors, if any regional rule needs them.
    pub fn feature_factors(&self) -> Option<&dyn FeatureFactors> {
        self.feature_factors.as_deref()
    }

    /// The density functions.
    pub fn densities(&self) -> &[Box<dyn Density>] {
        &self.densities
    }

    /// Whether any hook runs in `step`.
    pub fn has_step(&self, step: Step) -> bool {
        self.hooks.iter().any(|h| h.step() == step)
    }

    /// Runs the hooks of `step` on a chunk.
    pub fn run(&self, step: Step, chunk: &mut ChunkData<'_>) {
        for hook in self.hooks.iter().filter(|h| h.step() == step) {
            hook.run(chunk);
        }
    }
}
