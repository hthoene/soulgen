//! Deterministic hashing and noise: the numeric foundation of every SoulGen module.
//!
//! Everything here is a pure function of a seed and coordinates: no state, no allocation, the
//! same result on every thread and in every order (`docs/ARCHITECTURE.md`, "Determinism").
//!
//! - [`hash`]: seeds of parts and random values at lattice points.
//! - [`gradient`]: smooth gradient noise in 2D and 3D.
//! - [`fractal`]: octave sums of it, plain and ridged.
//! - [`warp`]: domain warping.
//! - [`cell`]: cell (Worley) noise: regions, borders, per-region values.
//! - [`outline`]: random lobes around a circle for organic outlines.

#![forbid(unsafe_code)]

pub mod cell;
pub mod fractal;
pub mod gradient;
pub mod hash;
pub mod outline;
pub mod warp;

pub use cell::{CellSample, Cells};
pub use fractal::{Fractal, FractalParams};
pub use gradient::{gradient2, gradient3};
pub use outline::Lobes;
pub use warp::Warp;
