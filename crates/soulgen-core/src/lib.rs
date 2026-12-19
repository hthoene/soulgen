//! SoulGen's core: what every generation module builds on and what the Soulshale plugin and
//! the tools drive.
//!
//! - [`density`]: density functions, the way SoulGen's terrain and climate reach Soulshale's
//!   built-in noise step (`docs/ARCHITECTURE.md`, "Who does what").
//! - [`chunk`] and [`hook`]: SoulGen's own parts of a step on a chunk's blocks.
//! - [`pipeline`]: one world's density functions and hooks, shared by every generation thread.
//! - [`block`]: block and biome ids resolved once, by name, from whoever hosts the pipeline.
//! - [`headless`]: running the pipeline without a server, for tools and tests.
//!
//! The crate knows nothing of Soulshale: the plugin adapts it, the tools run it directly.

#![forbid(unsafe_code)]

pub mod block;
pub mod chunk;
pub mod density;
pub mod error;
pub mod headless;
pub mod hook;
pub mod pipeline;
pub mod pos;
pub mod seed;

pub use error::{Error, Result};
