//! The pipeline of one world: its density functions and hooks. Built once when the world is
//! created, immutable afterwards and shared by every generation thread.

use crate::chunk::ChunkData;
use crate::density::Density;
use crate::hook::{Hook, Step};

/// What SoulGen generates for one world.
#[derive(Debug, Default)]
pub struct Pipeline {
    densities: Vec<Box<dyn Density>>,
    hooks: Vec<Box<dyn Hook>>,
}

impl Pipeline {
    /// Adds a density function.
    pub fn add_density(&mut self, density: Box<dyn Density>) {
        self.densities.push(density);
    }

    /// Adds a hook; hooks of a step run in the order they were added.
    pub fn add_hook(&mut self, hook: Box<dyn Hook>) {
        self.hooks.push(hook);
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
