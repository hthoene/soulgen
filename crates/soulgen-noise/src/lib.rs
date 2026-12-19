//! Deterministic hashing and noise: the numeric foundation of every SoulGen module.
//!
//! Everything here is a pure function of a seed and coordinates: no state, no allocation, the
//! same result on every thread and in every order (`docs/ARCHITECTURE.md`, "Determinism").
//! Gradient noise, fractal sums, domain warping and cell noise join [`hash`] here.

#![forbid(unsafe_code)]

pub mod hash;
