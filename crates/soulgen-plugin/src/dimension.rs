//! The dimensions SoulGen generates and how its density functions map to each dimension's
//! noise router. Each dimension has its own configuration folder, schema and world builder,
//! so the Nether or the End can follow as new entries.

use soulgen_config::Schema;
use soulgen_core::block::Resolver;
use soulgen_core::density::{Role, Wrapped};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::seed::WorldSeed;

/// A dimension SoulGen generates.
#[derive(Debug)]
pub(crate) struct Dimension {
    /// Its key (`minecraft:overworld`).
    pub(crate) key: &'static str,
    /// Its folder in the plugin's folder (presets and pinned worlds) and the prefix of its
    /// density function types (`soulgen:overworld/offset`).
    pub(crate) folder: &'static str,
    /// The schema of its configuration.
    pub(crate) schema: fn() -> Schema,
    /// Builds a world's pipeline.
    pub(crate) build:
        fn(&soulgen_config::Config, WorldSeed, &dyn Resolver) -> soulgen_core::Result<Pipeline>,
    /// The router inputs SoulGen replaces or, with a [`Wrapped`] role, wraps.
    pub(crate) inputs: &'static [Input],
}

/// A density function of the host's noise settings and what SoulGen gives in its place.
#[derive(Debug)]
pub(crate) struct Input {
    /// The type's name after the dimension's folder (`offset`, `caves/noodle`).
    pub(crate) name: &'static str,
    /// The noise router field or `worldgen/density_function` key it replaces (or wraps).
    pub(crate) target: &'static str,
    /// The value.
    pub(crate) source: Source,
}

/// Where an input's value comes from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Source {
    /// A density function of the pipeline, as `value * scale + add`.
    Role { role: Role, scale: f32, add: f32 },
    /// The same value everywhere.
    Constant(f32),
}

impl Source {
    const fn role(role: Role) -> Self {
        Source::Role {
            role,
            scale: 1.0,
            add: 0.0,
        }
    }
}

/// The Overworld on Vanilla's `minecraft:overworld` noise settings. Its `depth` is
/// `(128 - y) / 128 + offset`, zero at the surface: an offset of `(surface - 128) / 128` puts
/// the surface where SoulGen's model has it, and with it aquifers and surface rules. The
/// biome table's `depth` input counts instead from the model's cave level, which lies below
/// the high ground, so cave biomes reach down to bedrock as in Vanilla. `sloped_cheese` is the terrain density inside the caves and
/// the slides of `final_density`. `factor` only scales the preliminary surface estimate
/// (`depth * factor`), whose zero stays at the surface. Vanilla's continents, erosion and
/// ridges were used only by these, so they are no longer computed. The cave functions
/// (entrances, pillars, noodle, spaghetti) and the aquifers' noises stay Vanilla's, wrapped by
/// SoulGen's [`Wrapped`] roles where its pipeline has them.
const OVERWORLD: Dimension = Dimension {
    key: "minecraft:overworld",
    folder: "overworld",
    schema: soulgen_world::config::schema,
    build: soulgen_world::build,
    inputs: &[
        Input {
            name: "offset",
            target: "minecraft:overworld/offset",
            source: Source::Role {
                role: Role::Surface,
                scale: 1.0 / 128.0,
                add: -1.0,
            },
        },
        Input {
            name: "factor",
            target: "minecraft:overworld/factor",
            source: Source::Constant(4.0),
        },
        Input {
            name: "sloped_cheese",
            target: "minecraft:overworld/sloped_cheese",
            source: Source::role(Role::Terrain),
        },
        Input {
            name: "temperature",
            target: "temperature",
            source: Source::role(Role::Temperature),
        },
        Input {
            name: "vegetation",
            target: "vegetation",
            source: Source::role(Role::Humidity),
        },
        Input {
            name: "continents",
            target: "continents",
            source: Source::role(Role::Continentalness),
        },
        Input {
            name: "erosion",
            target: "erosion",
            source: Source::role(Role::Erosion),
        },
        Input {
            name: "ridges",
            target: "ridges",
            source: Source::role(Role::Ridges),
        },
        Input {
            name: "depth",
            target: "depth",
            source: Source::role(Role::Depth),
        },
        Input {
            name: "caves/entrances",
            target: "minecraft:overworld/caves/entrances",
            source: Source::role(Role::Wrap(Wrapped::CaveEntrances)),
        },
        Input {
            name: "caves/pillars",
            target: "minecraft:overworld/caves/pillars",
            source: Source::role(Role::Wrap(Wrapped::CavePillars)),
        },
        Input {
            name: "caves/noodle",
            target: "minecraft:overworld/caves/noodle",
            source: Source::role(Role::Wrap(Wrapped::CaveNoodle)),
        },
        Input {
            name: "caves/spaghetti_2d",
            target: "minecraft:overworld/caves/spaghetti_2d",
            source: Source::role(Role::Wrap(Wrapped::CaveSpaghetti2d)),
        },
        Input {
            name: "aquifers/barrier",
            target: "barrier",
            source: Source::role(Role::Wrap(Wrapped::AquiferBarrier)),
        },
        Input {
            name: "aquifers/floodedness",
            target: "fluid_level_floodedness",
            source: Source::role(Role::Wrap(Wrapped::AquiferFloodedness)),
        },
        Input {
            name: "aquifers/spread",
            target: "fluid_level_spread",
            source: Source::role(Role::Wrap(Wrapped::AquiferSpread)),
        },
        Input {
            name: "aquifers/lava",
            target: "lava",
            source: Source::role(Role::Wrap(Wrapped::AquiferLava)),
        },
    ],
};

/// Every dimension SoulGen generates: a `static`, as worlds are matched by their dimension's
/// address.
pub(crate) static DIMENSIONS: &[Dimension] = &[OVERWORLD];

/// The dimension with key `key`.
pub(crate) fn find(key: &str) -> Option<&'static Dimension> {
    DIMENSIONS.iter().find(|d| d.key == key)
}

impl Dimension {
    /// The density function type of `input` without the plugin's namespace.
    pub(crate) fn type_name(&self, input: &Input) -> String {
        format!("{}/{}", self.folder, input.name)
    }
}
