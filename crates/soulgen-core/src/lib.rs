//! SoulGen's core: what every generation module builds on and what the Soulshale plugin and
//! the tools drive.
//!
//! - [`density`]: density functions, the way SoulGen's terrain and climate reach Soulshale's
//!   built-in noise step (`docs/ARCHITECTURE.md`, "Who does what").
//! - [`chunk`] and [`hook`]: SoulGen's own parts of a step on a chunk's blocks.
//! - [`pipeline`]: one world's density functions, hooks, feature rules and spawn finder, shared by every
//!   generation thread.
//! - [`block`]: block and biome ids resolved once, by name, from whoever hosts the pipeline.
//! - [`field`] and [`role`]: the world model's 2D fields (height, water, rivers, climate,
//!   landform), sampled per column and per area without a server, and the roles of the modules
//!   that make them; [`course`] the shape of a river along a reach.
//! - [`sculpt`]: sparse 3D shapes in the terrain density (floating islands, arches).
//! - [`object`]: large objects of blocks (giant trees, crystal fields), drawn by every chunk
//!   they overlap.
//! - [`headless`]: running the pipeline without a server, for tools and tests.
//! - [`cache`] and [`scratch`]: shared bounded caches and per-thread working memory: the
//!   levels of caching of `docs/ARCHITECTURE.md`, "Memory and speed".
//! - [`tree`]: the tree species role and the canvas trees grow on in the populate step.
//! - [`testing`]: golden and determinism test helpers.
//! - [`wonder_grid`]: the jittered cell grid where sited highlights may stand.
//!
//! The crate knows nothing of Soulshale: the plugin adapts it, the tools run it directly.

#![forbid(unsafe_code)]

pub mod block;
pub mod cache;
pub mod cave;
pub mod chunk;
pub mod course;
pub mod density;
pub mod error;
pub mod field;
pub mod headless;
pub mod hook;
pub mod object;
pub mod pipeline;
pub mod pos;
pub mod role;
pub mod scratch;
pub mod sculpt;
pub mod seed;
pub mod testing;
pub mod tree;
pub mod wonder_grid;

pub use error::{Error, Result};
