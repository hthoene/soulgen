//! What a world's configuration may contain: every module's section and the built-in presets.
//!
//! A module with options declares its section next to its code
//! ([`soulgen_config::options!`] and [`soulgen_config::Section`]) and adds one line here; the
//! core stays untouched. `docs/config-reference.md` is generated from this schema.

use soulgen_config::{DEFAULT_PRESET, Schema};

use crate::climate::ClimateConfig;
use crate::continents::ContinentsConfig;
use crate::flora::TreesConfig;
use crate::hydrology::{LakesConfig, RiversConfig};
use crate::landforms::LandformsConfig;
use crate::nature::NatureConfig;
use crate::sites::SitesConfig;
use crate::spawn::SpawnConfig;
use crate::surface::SurfaceConfig;
use crate::tuning::boosts::BoostsConfig;
use crate::tuning::{FeaturesConfig, OresConfig};
use crate::wonders::WondersConfig;

/// The schema of SoulGen's world: sections in module order, then the built-in presets.
pub fn schema() -> Schema {
    Schema::new()
        .section::<ContinentsConfig>()
        .section::<ClimateConfig>()
        .section::<LandformsConfig>()
        .section::<RiversConfig>()
        .section::<LakesConfig>()
        .section::<SitesConfig>()
        .section::<WondersConfig>()
        .section::<SurfaceConfig>()
        .section::<SpawnConfig>()
        .section::<NatureConfig>()
        .section::<TreesConfig>()
        .section::<OresConfig>()
        .section::<BoostsConfig>()
        .section::<FeaturesConfig>()
        .preset(DEFAULT_PRESET, "")
        .preset("calm", include_str!("presets/calm.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checked-in reference matches the schema; `SOULGEN_BLESS=1` rewrites it.
    #[test]
    fn reference_is_current() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/config-reference.md"
        );
        let reference = schema().reference();
        if std::env::var_os("SOULGEN_BLESS").is_some() {
            std::fs::write(path, &reference).unwrap();
        }
        let current = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            current == reference,
            "docs/config-reference.md is stale: run `SOULGEN_BLESS=1 cargo test -p soulgen-world reference`"
        );
    }

    #[test]
    fn built_in_presets_are_valid() {
        let schema = schema();
        for preset in schema.presets() {
            schema.resolve(preset, None).unwrap();
        }
    }
}
