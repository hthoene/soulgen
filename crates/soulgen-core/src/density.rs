//! Density functions: SoulGen's terrain and climate as values at block positions, sampled by
//! Soulshale's built-in noise step in place of Vanilla's inputs of the same role.

use std::fmt;

/// Which input of the built-in noise router a density function replaces: a named density
/// function of the dimension (`minecraft:overworld/offset`) or a router field (`temperature`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A named density function, by key.
    Named(&'static str),
    /// A field of the noise router, by name.
    Router(&'static str),
}

/// A density function: a pure function of position (and the world seed it was built with).
/// Called from many threads at once on batches of positions, never per block.
pub trait Density: Send + Sync + fmt::Debug {
    /// The input it replaces.
    fn target(&self) -> Target;
    /// The smallest and largest value it can return; the host skips sampling where these
    /// bounds already decide the result.
    fn bounds(&self) -> (f64, f64);
    /// Writes the value at each of `positions` (block `[x, y, z]`) to `out` (same length).
    fn sample(&self, positions: &[[i32; 3]], out: &mut [f64]);
}
