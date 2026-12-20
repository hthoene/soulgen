//! What a world's configuration may contain: every module's section and the built-in presets.
//!
//! A module with options declares its section next to its code
//! ([`soulgen_config::options!`] and [`soulgen_config::Section`]) and adds one line here; the
//! core stays untouched. `docs/config-reference.md` is generated from this schema.

use soulgen_config::{DEFAULT_PRESET, Schema};

use crate::caves::CavesConfig;
use crate::climate::ClimateConfig;
use crate::continents::ContinentsConfig;
use crate::fantasy::FantasyConfig;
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
        .section::<FantasyConfig>()
        .section::<WondersConfig>()
        .section::<CavesConfig>()
        .section::<SurfaceConfig>()
        .section::<SpawnConfig>()
        .section::<NatureConfig>()
        .section::<TreesConfig>()
        .section::<OresConfig>()
        .section::<BoostsConfig>()
        .section::<FeaturesConfig>()
        .preset(DEFAULT_PRESET, "")
        .preset(CALM_PRESET, include_str!("presets/calm.toml"))
        .preset(
            VANILLA_CAVES_PRESET,
            include_str!("presets/vanilla_caves.toml"),
        )
}

/// The preset of the realistic look (`plugin:soulgen:calm`).
pub const CALM_PRESET: &str = "calm";

/// The preset of Vanilla's underground (`plugin:soulgen:vanilla_caves`): no cave plan.
pub const VANILLA_CAVES_PRESET: &str = "vanilla_caves";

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

    #[test]
    fn calm_switches_fantasy_off_and_keeps_natural_wonders() {
        let calm = schema().resolve(CALM_PRESET, None).unwrap();
        let fantasy = calm.section::<FantasyConfig>().unwrap();
        assert!(!fantasy.enabled);
        let wonders = calm.section::<WondersConfig>().unwrap();
        assert!(wonders.enabled);
        assert!(wonders.highlight.fill < WondersConfig::default().highlight.fill);
        let caves = calm.section::<CavesConfig>().unwrap();
        assert!(caves.enabled);
        assert!(caves.highlight.fill < CavesConfig::default().highlight.fill);
        assert!(caves.provinces.strength < 1.0);
    }

    #[test]
    fn vanilla_caves_plans_no_caves() {
        let vanilla = schema().resolve(VANILLA_CAVES_PRESET, None).unwrap();
        assert!(!vanilla.section::<CavesConfig>().unwrap().enabled);
    }
}
