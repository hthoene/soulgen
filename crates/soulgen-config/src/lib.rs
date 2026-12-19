//! SoulGen's configuration: one typed tree, read from TOML, layered as built-in defaults <
//! preset < the server's file, and validated as a whole before a world is generated
//! (`docs/ARCHITECTURE.md`, "Configuration").

#![forbid(unsafe_code)]

use std::fmt;

use serde::Deserialize;

/// The version of the configuration format this build reads.
pub const VERSION: u32 = 1;

/// The configuration of SoulGen for one world.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// The format version of the file.
    pub version: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self { version: VERSION }
    }
}

/// Why a configuration was refused: every problem found, each with its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub Vec<String>);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("; "))
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Reads a configuration from TOML; missing values take their defaults.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(|e| ConfigError(vec![e.to_string()]))?;
        config.validate()?;
        Ok(config)
    }

    /// Checks every value; the error lists all problems at once.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let mut problems = Vec::new();
        if self.version != VERSION {
            problems.push(format!(
                "version: {} is not supported (this build reads {VERSION})",
                self.version
            ));
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(ConfigError(problems))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_is_the_default() {
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn unknown_keys_and_versions_are_refused() {
        assert!(Config::from_toml("rivres = 1").is_err());
        assert!(Config::from_toml("version = 2").is_err());
    }
}
