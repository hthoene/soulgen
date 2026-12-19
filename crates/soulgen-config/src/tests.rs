//! Tests of layering, validation and pinning with sections as modules declare them.

use std::path::PathBuf;

use crate::{Config, Problems, Schema, Section, pin};

crate::options! {
    /// Test rivers.
    pub(crate) struct Rivers {
        /// Smallest depth, in blocks.
        pub(crate) depth_min: u32 = 2, 1..=8;
        /// Largest depth, in blocks.
        pub(crate) depth_max: u32 = 10, 1..=24;
        /// Whether rivers meander.
        pub(crate) meanders: bool = true;
    }
}

impl Section for Rivers {
    const NAME: &'static str = "rivers";

    fn rules(&self, problems: &mut Problems) {
        if self.depth_min > self.depth_max {
            problems.push("rivers.depth_min", "is above rivers.depth_max");
        }
    }
}

crate::options! {
    /// Test oceans.
    pub(crate) struct Oceans {
        /// Share of the world under the sea.
        pub(crate) share: f64 = 0.6, 0.0..=1.0;
    }
}

impl Section for Oceans {
    const NAME: &'static str = "oceans";
}

fn schema() -> Schema {
    Schema::new()
        .section::<Rivers>()
        .section::<Oceans>()
        .preset("default", "")
        .preset("epic", "[rivers]\ndepth_max = 20\n[oceans]\nshare = 0.7")
}

fn errors(result: Result<Config, crate::ConfigError>) -> Vec<String> {
    result.unwrap_err().0
}

#[test]
fn layers_apply_in_order() {
    let schema = schema();
    let default = schema.resolve("", None).unwrap();
    assert_eq!(default.section::<Rivers>().unwrap(), Rivers::default());
    let epic = schema
        .resolve(
            "epic",
            Some(("presets/epic.toml", "[rivers]\ndepth_min = 4")),
        )
        .unwrap();
    let rivers: Rivers = epic.section().unwrap();
    assert_eq!((rivers.depth_min, rivers.depth_max), (4, 20));
    assert_eq!(epic.section::<Oceans>().unwrap().share, 0.7);
    let own = schema
        .resolve("mine", Some(("presets/mine.toml", "[oceans]\nshare = 0.1")))
        .unwrap();
    assert_eq!(own.section::<Oceans>().unwrap().share, 0.1);
    assert_eq!(own.section::<Rivers>().unwrap(), Rivers::default());
}

#[test]
fn every_problem_is_reported_with_its_path() {
    let schema = schema();
    let text = "version = 2\nrivres = 1\n[rivers]\ndepth_max = \"deep\"\n[oceans]\nshar = 1";
    assert_eq!(
        errors(schema.resolve("x", Some(("presets/x.toml", text)))),
        [
            "presets/x.toml: oceans.shar: unknown field `shar`, expected `share`",
            "presets/x.toml: rivers.depth_max: invalid type: string \"deep\", expected u32",
            "presets/x.toml: rivres: unknown section",
            "presets/x.toml: version: 2 is not supported (this build reads 1)",
        ]
    );
    let text = "[rivers]\ndepth_min = 9\ndepth_max = 3\n[oceans]\nshare = 1.5";
    assert_eq!(
        errors(schema.resolve("default", Some(("presets/default.toml", text)))),
        [
            "rivers.depth_min: 9 is above 8",
            "rivers.depth_min: is above rivers.depth_max",
            "oceans.share: 1.5 is above 1",
        ]
    );
    assert_eq!(
        errors(schema.resolve("calm", None)),
        ["unknown preset \"calm\" (built in: default, epic; or add presets/calm.toml)"]
    );
    assert_eq!(errors(schema.load("w.toml", "[rivers")).len(), 1);
}

#[test]
fn pinned_form_reads_back_identically() {
    let schema = schema();
    let epic = schema.resolve("epic", None).unwrap();
    assert_eq!(schema.load("w.toml", &epic.to_toml()).unwrap(), epic);
}

#[test]
fn worlds_keep_their_pinned_configuration() {
    let dir = scratch_dir("pin");
    let schema = schema();
    std::fs::create_dir_all(dir.join("presets")).unwrap();
    std::fs::write(dir.join("presets/epic.toml"), "[oceans]\nshare = 0.3").unwrap();
    let first = pin::world_config(&schema, &dir, "world", "epic").unwrap();
    assert_eq!(first.section::<Oceans>().unwrap().share, 0.3);
    assert!(dir.join("worlds/world.toml").is_file());

    // Editing the preset changes new worlds, not the pinned one.
    std::fs::write(dir.join("presets/epic.toml"), "[oceans]\nshare = 0.9").unwrap();
    assert_eq!(
        pin::world_config(&schema, &dir, "world", "epic").unwrap(),
        first
    );
    let other = pin::world_config(&schema, &dir, "other", "epic").unwrap();
    assert_eq!(other.section::<Oceans>().unwrap().share, 0.9);

    assert!(pin::world_config(&schema, &dir, "../escape", "").is_err());
    assert!(pin::world_config(&schema, &dir, "w", "a/b").is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reference_documents_sections_and_presets() {
    let reference = schema().reference();
    assert!(reference.contains("Built-in presets: `default`, `epic`."));
    assert!(reference.contains("## `[rivers]`\n\nTest rivers.\n"));
    assert!(reference.contains(
        "### `rivers.depth_max`\n\nLargest depth, in blocks.\n\nType `u32`, default `10`, range `1..=24`.\n"
    ));
}

/// An empty folder of this test process.
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("soulgen-config-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}
