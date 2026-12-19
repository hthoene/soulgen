//! Hooks: SoulGen's own part of a generation step, run on a chunk right after the built-in
//! part of the same step (`docs/ARCHITECTURE.md`, "Who does what").

use std::fmt;

use crate::chunk::ChunkData;

/// The steps SoulGen has hooks in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    /// After the built-in terrain: water of rivers and lakes, waterfalls.
    Noise,
    /// After the built-in surface rules: riverbeds, banks, paths.
    Surface,
    /// After the built-in features, on the 3×3 chunks around each chunk: trees, vegetation.
    Populate,
}

impl Step {
    /// Every step, in the order they run.
    pub const ALL: [Self; 3] = [Self::Noise, Self::Surface, Self::Populate];
}

/// SoulGen's part of one step. Called from many threads at once; it changes only the chunk it
/// is given and allocates nothing in steady state (`docs/CODE_GUIDELINES.md`, "Hot paths").
pub trait Hook: Send + Sync + fmt::Debug {
    /// The step it runs in.
    fn step(&self) -> Step;
    /// Runs on one chunk (or the area around one in [`Step::Populate`]).
    fn run(&self, chunk: &mut ChunkData<'_>);
}
