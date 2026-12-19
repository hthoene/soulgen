//! The configuration files in the plugin's folder and the pinning of each world's effective
//! configuration (`docs/ARCHITECTURE.md`, "Configuration"):
//!
//! - `presets/<preset>.toml`: the server's presets, laid over the built-in one of that name;
//! - `worlds/<world>.toml`: the effective configuration of a world, written when the world is
//!   created and read from then on, so editing a preset never changes an existing world.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::problems::ConfigError;
use crate::schema::{Config, DEFAULT_PRESET, Schema};

/// The folder of the server's preset files.
pub const PRESETS_DIR: &str = "presets";

/// The folder of the pinned world configurations.
pub const WORLDS_DIR: &str = "worlds";

/// The effective configuration of world `world`, which chose `preset` (empty: the default).
///
/// If `dir/worlds/<world>.toml` exists, it is the configuration (the preset no longer
/// matters). Otherwise the preset is resolved ([`Schema::resolve`] with
/// `dir/presets/<preset>.toml`) and pinned to that file.
pub fn world_config(
    schema: &Schema,
    dir: &Path,
    world: &str,
    preset: &str,
) -> Result<Config, ConfigError> {
    let preset = if preset.is_empty() {
        DEFAULT_PRESET
    } else {
        preset
    };
    let world_file = format!("{WORLDS_DIR}/{}.toml", file_name("world", world)?);
    if let Some(text) = read(dir, &world_file)? {
        return schema.load(&world_file, &text);
    }
    let preset_file = format!("{PRESETS_DIR}/{}.toml", file_name("preset", preset)?);
    let preset_text = read(dir, &preset_file)?;
    let config = schema.resolve(
        preset,
        preset_text
            .as_deref()
            .map(|text| (preset_file.as_str(), text)),
    )?;
    let pinned = format!(
        "# The configuration of world {world:?}, pinned from preset {preset:?} when the world \
         was created.\n# SoulGen generates this world with these values from now on. Delete \
         this file to re-pin it to its preset\n# (new chunks may then not match old ones).\n\n{}",
        config.to_toml()
    );
    let path = dir.join(&world_file);
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, pinned))
        .map_err(|e| error(&world_file, format_args!("cannot be written: {e}")))?;
    Ok(config)
}

/// `name` as a file name: letters, digits, `-`, `_` and `.`, not starting with `.`.
fn file_name<'a>(kind: &str, name: &'a str) -> Result<&'a str, ConfigError> {
    let valid = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(name)
    } else {
        Err(error(
            kind,
            format_args!("{name:?} is no valid name (letters, digits, - _ .)"),
        ))
    }
}

/// The text of `dir/file`, `None` if it does not exist.
fn read(dir: &Path, file: &str) -> Result<Option<String>, ConfigError> {
    match fs::read_to_string(dir.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(error(file, format_args!("cannot be read: {e}"))),
    }
}

fn error(at: &str, message: std::fmt::Arguments<'_>) -> ConfigError {
    ConfigError(vec![format!("{at}: {message}")])
}
