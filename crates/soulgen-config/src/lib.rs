//! SoulGen's configuration framework (`docs/ARCHITECTURE.md`, "Configuration"): typed option
//! tables, the layers a world's configuration is read from (built-in defaults < built-in preset
//! < the server's preset file), validation that reports every problem with its path, pinning of
//! each world's effective configuration, and the generated option reference.
//!
//! The crate owns no module's options: each module declares its section next to its code with
//! [`options!`] and [`Section`], and the world crate registers the sections in its [`Schema`].
//! The configuration is resolved once per world, before generation; nothing here runs per chunk.
//!
//! - [`options`]: the [`Options`] trait and the [`options!`] macro;
//! - [`schema`]: sections, presets, layering and the effective [`Config`];
//! - [`pin`]: the files in the plugin's folder and pinning per world;
//! - [`problems`]: collecting problems with their paths.

#![forbid(unsafe_code)]

pub mod options;
pub mod pin;
pub mod problems;
pub mod schema;

pub use options::{OptionDoc, Options};
pub use problems::{ConfigError, Problems, join};
pub use schema::{Config, DEFAULT_PRESET, Schema, Section, VERSION};

#[cfg(test)]
mod tests;
