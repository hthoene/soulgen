//! Errors of building a pipeline. Generation itself does not fail: a running hook handles what
//! it meets (`docs/CODE_GUIDELINES.md`, "Errors").

use std::fmt;

/// Why a world's pipeline could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The host does not know a block or biome SoulGen needs.
    Unknown {
        /// `block` or `biome`.
        kind: &'static str,
        /// Its key, e.g. `minecraft:oak_log`.
        key: String,
    },
    /// The configuration is invalid; the message lists every problem.
    Config(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown { kind, key } => write!(f, "unknown {kind} {key:?}"),
            Self::Config(message) => write!(f, "invalid configuration: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// The result of building a pipeline.
pub type Result<T, E = Error> = std::result::Result<T, E>;
