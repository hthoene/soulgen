//! The built-in wonder kinds: where each fits (climate, landform, ground) and how much ground it
//! takes, by the plan's catalogue (`docs/design/fantasy-nature.md`, sections 1 and 3).
//!
//! Most kinds are a [`Profile`]: climate ranges, weights by landform and a footprint. A kind
//! that needs more implements [`WonderKind`] in a file of its own. Adding a kind: its options
//! field in [`WondersConfig`] and one line in [`REGISTRY`].

use soulgen_core::field::ColumnSample;
use soulgen_core::role::{WonderGround, WonderKind, WonderTier};

use super::shaped::Shaping;
use super::{KindOptions, WondersConfig};
use crate::fantasy::FantasyConfig;

/// How far outside its climate ranges a kind still fits, fading to nothing.
const CLIMATE_MARGIN: f32 = 0.1;
/// Erosion below which land is Vanilla's mountain zone (no village biome there).
const MOUNTAIN_EROSION: f32 = -0.375;

/// One registered kind: its options in the configuration and the kind.
#[derive(Clone, Copy)]
pub(super) struct Entry {
    /// Its options.
    pub(super) options: fn(&WondersConfig) -> &KindOptions,
    /// The kind.
    pub(super) kind: &'static dyn WonderKind,
    /// How the world model shapes it into the ground, if it does ([`super::shaped`]).
    pub(super) shape: Option<Shaping>,
}

/// Every built-in kind; their indices are the kinds of [`super::Wonder`].
pub(super) const REGISTRY: [Entry; 18] = [
    Entry {
        options: |c| &c.floating_islands,
        kind: &FLOATING_ISLANDS,
        shape: None,
    },
    Entry {
        options: |c| &c.giant_arches,
        kind: &GIANT_ARCHES,
        shape: None,
    },
    Entry {
        options: |c| &c.sea_stacks,
        kind: &SEA_STACKS,
        shape: None,
    },
    Entry {
        options: |c| &c.volcanoes,
        kind: &VOLCANOES,
        shape: Some(Shaping::Volcano),
    },
    Entry {
        options: |c| &c.cenotes,
        kind: &CENOTES,
        shape: Some(Shaping::Cenote),
    },
    Entry {
        options: |c| &c.sea_karst,
        kind: &SEA_KARST,
        shape: Some(Shaping::SeaKarst),
    },
    Entry {
        options: |c| &c.giant_trees,
        kind: &GIANT_TREES,
        shape: None,
    },
    Entry {
        options: |c| &c.mushroom_forests,
        kind: &MUSHROOM_FORESTS,
        shape: None,
    },
    Entry {
        options: |c| &c.hoodoo_valleys,
        kind: &HOODOO_VALLEYS,
        shape: None,
    },
    Entry {
        options: |c| &c.crystal_fields,
        kind: &CRYSTAL_FIELDS,
        shape: None,
    },
    Entry {
        options: |c| &c.glowing_lakes,
        kind: &GLOWING_LAKES,
        shape: None,
    },
    Entry {
        options: |c| &c.hot_springs,
        kind: &HOT_SPRINGS,
        shape: None,
    },
    Entry {
        options: |c| &c.world_tree,
        kind: &WORLD_TREE,
        shape: None,
    },
    Entry {
        options: |c| &c.floating_archipelago,
        kind: &FLOATING_ARCHIPELAGO,
        shape: None,
    },
    Entry {
        options: |c| &c.caldera_lake,
        kind: &CALDERA_LAKE,
        shape: None,
    },
    Entry {
        options: |c| &c.great_canyon,
        kind: &GREAT_CANYON,
        shape: None,
    },
    Entry {
        options: |c| &c.dripstone_grottos,
        kind: &DRIPSTONE_GROTTOS,
        shape: None,
    },
    Entry {
        options: |c| &c.sinter_terraces,
        kind: &SINTER_TERRACES,
        shape: None,
    },
];

/// One kind of a world, enabled.
#[derive(Debug)]
pub(super) struct Member {
    /// Its index in the registry: [`Wonder::kind`].
    pub(super) index: u16,
    pub(super) kind: &'static dyn WonderKind,
    /// Its frequency, times the fantasy factor for fantasy kinds.
    pub(super) factor: f64,
    /// Smallest and largest size.
    pub(super) sizes: (i32, i32),
    /// How the world model shapes it into the ground, if it does: then [`super::ShapedWonders`]
    /// sites it.
    pub(super) shape: Option<Shaping>,
}

/// The enabled kinds of `config` with the fantasy dial `fantasy`, in the registry's order.
pub(super) fn members(config: &WondersConfig, fantasy: &FantasyConfig) -> Vec<Member> {
    REGISTRY
        .iter()
        .zip(0..)
        .filter_map(|(entry, index)| {
            let options = (entry.options)(config);
            let factor = options.frequency
                * if entry.kind.fantasy() {
                    fantasy.factor()
                } else {
                    1.0
                };
            (config.enabled && options.enabled && factor > 0.0).then_some(Member {
                index,
                kind: entry.kind,
                factor,
                sizes: (options.min_size, options.max_size),
                shape: entry.shape,
            })
        })
        .collect()
}

/// A kind described by data: where it fits and how much ground it takes.
#[derive(Debug)]
pub(super) struct Profile {
    name: &'static str,
    tier: WonderTier,
    fantasy: bool,
    ground: WonderGround,
    /// Temperatures where it fits fully.
    temperature: (f32, f32),
    /// Humidities where it fits fully.
    humidity: (f32, f32),
    /// Highest erosion it stands at (Vanilla's mountain zone lies below [`MOUNTAIN_EROSION`]).
    max_erosion: f32,
    /// Weights by landform name...
    landforms: &'static [(&'static str, f64)],
    /// ...and of every other landform.
    other: f64,
    /// Smallest and largest size, in blocks.
    sizes: (i32, i32),
    /// The footprint's radius: tenths of the size, and blocks added to them.
    radius: (i32, i32),
    /// Whether trees and natural features keep off its footprint.
    clears: bool,
    /// The radius structure sites keep their clearance from, if not the footprint's: tenths of
    /// the size and blocks added to them.
    sites: Option<(i32, i32)>,
}

impl WonderKind for Profile {
    fn name(&self) -> &str {
        self.name
    }

    fn tier(&self) -> WonderTier {
        self.tier
    }

    fn fantasy(&self) -> bool {
        self.fantasy
    }

    fn ground(&self) -> WonderGround {
        self.ground
    }

    fn sizes(&self) -> (i32, i32) {
        self.sizes
    }

    fn weight(&self, column: &ColumnSample, landform: Option<&str>) -> f64 {
        if column.climate.erosion > self.max_erosion {
            return 0.0;
        }
        let landform = landform
            .and_then(|name| self.landforms.iter().find(|(n, _)| *n == name))
            .map_or(self.other, |(_, w)| *w);
        let climate = fit(column.climate.temperature, self.temperature)
            * fit(column.climate.humidity, self.humidity);
        landform * f64::from(climate)
    }

    fn radius(&self, size: i32) -> i32 {
        size.saturating_mul(self.radius.0) / 10 + self.radius.1
    }

    fn site_radius(&self, size: i32) -> i32 {
        self.sites.map_or_else(
            || self.radius(size),
            |(tenths, blocks)| size.saturating_mul(tenths) / 10 + blocks,
        )
    }

    fn clears(&self) -> bool {
        self.clears
    }
}

/// How well `v` fits the range `(low, high)`: 1 inside, fading to 0 over [`CLIMATE_MARGIN`].
fn fit(v: f32, (low, high): (f32, f32)) -> f32 {
    let outside = (low - v).max(v - high).max(0.0);
    (1.0 - outside / CLIMATE_MARGIN).max(0.0)
}

/// Every temperature or humidity.
const ANY: (f32, f32) = (-1.0, 1.0);
/// Temperate: Vanilla's two middle temperature levels and the cool one below (plains,
/// forests, taiga, meadows, cherry groves), not snowy and not hot.
const TEMPERATE: (f32, f32) = (-0.45, 0.55);
/// Warm and hot: jungles, savannas, deserts, badlands.
const WARM: (f32, f32) = (0.2, 1.0);
/// Hot: deserts and badlands.
const HOT: (f32, f32) = (0.55, 1.0);
/// Cold and cool: taiga, snowy land, cold peaks.
const COLD: (f32, f32) = (-1.0, 0.2);
/// Wet: dark forests, swamps, jungles.
const WET: (f32, f32) = (0.3, 1.0);
/// Humid: forests and wetter land.
const HUMID: (f32, f32) = (-0.1, 1.0);
/// Dry: deserts, badlands, savannas.
const DRY: (f32, f32) = (-1.0, 0.1);

/// The meadows, plains and forests islands float above.
const OPEN_LAND: &[(&str, f64)] = &[
    ("plains", 1.0),
    ("hills", 1.0),
    ("plateaus", 0.6),
    ("mountains", 0.3),
];

const FLOATING_ISLANDS: Profile = Profile {
    name: "floating_islands",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: TEMPERATE,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: OPEN_LAND,
    other: 0.0,
    sizes: (40, 240),
    radius: (5, 8),
    clears: true,
    sites: None,
};

const GIANT_ARCHES: Profile = Profile {
    name: "giant_arches",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: ANY,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("mesas", 1.0),
        ("canyons", 1.0),
        ("karst", 0.8),
        ("plateaus", 0.8),
        ("tepuis", 0.6),
        ("escarpments", 0.5),
        ("mountains", 0.6),
        ("hills", 0.2),
    ],
    other: 0.0,
    sizes: (24, 120),
    radius: (6, 6),
    clears: true,
    sites: None,
};

const SEA_STACKS: Profile = Profile {
    name: "sea_stacks",
    tier: WonderTier::Highlight,
    fantasy: false,
    ground: WonderGround::Coast,
    temperature: ANY,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[],
    other: 1.0,
    sizes: (24, 200),
    radius: (5, 4),
    clears: true,
    sites: None,
};

/// Volcanoes: in the mountains, where Vanilla grows no village biome, and in the hills and
/// highlands of forests and jungles (Vanilla's forest, birch, dark forest and jungle climates);
/// never where plains, meadows, savannas, deserts, taiga or snowy plains grow.
#[derive(Debug)]
struct Volcanoes;

/// Temperatures of the wooded climates volcanoes stand in outside the mountains, so the fade of
/// [`fit`] ends where Vanilla's village biomes begin (-0.15 and 0.55).
const WOODED_TEMPERATURE: (f32, f32) = (-0.05, 0.45);
/// Humidities of the wooded climates: the fade ends at -0.1, where plains and savannas begin.
const WOODED_HUMIDITY: (f32, f32) = (0.0, 1.0);

const VOLCANOES: Volcanoes = Volcanoes;

impl WonderKind for Volcanoes {
    fn name(&self) -> &'static str {
        "volcanoes"
    }

    fn tier(&self) -> WonderTier {
        WonderTier::Highlight
    }

    fn fantasy(&self) -> bool {
        true
    }

    fn ground(&self) -> WonderGround {
        WonderGround::Land
    }

    fn sizes(&self) -> (i32, i32) {
        (120, 480)
    }

    fn weight(&self, column: &ColumnSample, landform: Option<&str>) -> f64 {
        let landform = match landform {
            Some("mountains") => 1.0,
            Some("hills") => 0.8,
            Some("great_peaks" | "plateaus" | "mesas") => 0.6,
            Some("escarpments") => 0.5,
            Some("karst" | "canyons") => 0.4,
            _ => 0.0,
        };
        let climate = &column.climate;
        let place = if climate.erosion < MOUNTAIN_EROSION {
            1.0
        } else {
            fit(climate.temperature, WOODED_TEMPERATURE) * fit(climate.humidity, WOODED_HUMIDITY)
        };
        landform * f64::from(place)
    }

    /// The cone's base, its outline swinging out a tenth.
    fn radius(&self, size: i32) -> i32 {
        size * 11 / 20 + 2
    }

    /// Trees root on the soil the cone keeps at its foot and between the ash of its slopes; the
    /// crater and the rock around it hold none.
    fn clears(&self) -> bool {
        false
    }
}

const CENOTES: Profile = Profile {
    name: "cenotes",
    tier: WonderTier::Highlight,
    fantasy: false,
    ground: WonderGround::Land,
    // Warm and mild land, from jungles and savannas to temperate forests.
    temperature: (0.0, 1.0),
    humidity: (-0.1, 1.0),
    max_erosion: 1.0,
    landforms: &[
        ("karst", 1.0),
        ("plains", 0.6),
        ("hills", 0.6),
        ("plateaus", 0.4),
        ("escarpments", 0.3),
    ],
    other: 0.0,
    sizes: (16, 80),
    radius: (5, 8),
    clears: true,
    sites: None,
};

const SEA_KARST: Profile = Profile {
    name: "sea_karst",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Coast,
    temperature: WARM,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[],
    other: 1.0,
    sizes: (60, 260),
    radius: (5, 4),
    clears: true,
    sites: None,
};

const GIANT_TREES: Profile = Profile {
    name: "giant_trees",
    tier: WonderTier::Highlight,
    fantasy: false,
    ground: WonderGround::Land,
    temperature: (-0.6, 0.55),
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("plains", 0.8),
        ("hills", 1.0),
        ("plateaus", 0.5),
        ("mountains", 0.3),
        ("karst", 0.6),
    ],
    other: 0.0,
    sizes: (24, 80),
    radius: (5, 6),
    clears: true,
    sites: None,
};

const MUSHROOM_FORESTS: Profile = Profile {
    name: "mushroom_forests",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: (-0.15, 0.55),
    humidity: WET,
    max_erosion: 1.0,
    landforms: &[("plains", 1.0), ("hills", 0.8)],
    other: 0.0,
    sizes: (60, 260),
    radius: (5, 4),
    clears: true,
    sites: None,
};

const HOODOO_VALLEYS: Profile = Profile {
    name: "hoodoo_valleys",
    tier: WonderTier::Highlight,
    fantasy: false,
    ground: WonderGround::Land,
    temperature: HOT,
    humidity: DRY,
    max_erosion: 1.0,
    landforms: &[
        ("mesas", 1.0),
        ("canyons", 1.0),
        ("plateaus", 0.6),
        ("dunes", 0.3),
        ("plains", 0.3),
    ],
    other: 0.0,
    sizes: (60, 260),
    radius: (5, 4),
    clears: true,
    sites: None,
};

const CRYSTAL_FIELDS: Profile = Profile {
    name: "crystal_fields",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: ANY,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("hills", 1.0),
        ("mountains", 0.8),
        ("mesas", 0.6),
        ("plateaus", 0.5),
        ("canyons", 0.5),
        ("escarpments", 0.5),
    ],
    other: 0.0,
    sizes: (24, 90),
    radius: (6, 16),
    clears: true,
    sites: None,
};

const GLOWING_LAKES: Profile = Profile {
    name: "glowing_lakes",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Lake,
    temperature: TEMPERATE,
    humidity: (0.1, 1.0),
    max_erosion: 1.0,
    landforms: &[],
    other: 1.0,
    sizes: (16, 120),
    radius: (5, 4),
    clears: false,
    sites: None,
};

const HOT_SPRINGS: Profile = Profile {
    name: "hot_springs",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: COLD,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("mountains", 1.0),
        ("plateaus", 0.8),
        ("hills", 0.5),
        ("great_peaks", 0.4),
    ],
    other: 0.0,
    sizes: (16, 90),
    radius: (5, 6),
    clears: true,
    sites: None,
};

const SINTER_TERRACES: Profile = Profile {
    name: "sinter_terraces",
    tier: WonderTier::Highlight,
    fantasy: true,
    ground: WonderGround::Land,
    // Not where the pools freeze over.
    temperature: (-0.15, 1.0),
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("hills", 1.0),
        ("escarpments", 0.8),
        ("mountains", 0.6),
        ("plateaus", 0.6),
        ("mesas", 0.5),
        ("canyons", 0.3),
        ("plains", 0.2),
    ],
    other: 0.0,
    sizes: (16, 120),
    radius: (6, 10),
    clears: true,
    sites: None,
};

const WORLD_TREE: Profile = Profile {
    name: "world_tree",
    tier: WonderTier::Legendary,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: TEMPERATE,
    humidity: HUMID,
    max_erosion: 1.0,
    landforms: &[("plains", 1.0), ("hills", 1.0), ("plateaus", 0.4)],
    other: 0.0,
    sizes: (70, 160),
    radius: (5, 8),
    clears: true,
    sites: None,
};

const FLOATING_ARCHIPELAGO: Profile = Profile {
    name: "floating_archipelago",
    tier: WonderTier::Legendary,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: TEMPERATE,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: OPEN_LAND,
    other: 0.0,
    sizes: (200, 800),
    radius: (5, 8),
    clears: true,
    // Its islands spread over hundreds of blocks and each keeps off structure sites itself
    // (`sculpts/islands.rs`), so villages may stand between them: only the core with the main
    // island keeps the clearance. The whole footprint almost never finds that room.
    sites: Some((2, 2)),
};

const CALDERA_LAKE: Profile = Profile {
    name: "caldera_lake",
    tier: WonderTier::Legendary,
    fantasy: true,
    ground: WonderGround::Land,
    temperature: ANY,
    humidity: ANY,
    max_erosion: MOUNTAIN_EROSION,
    landforms: &[("mountains", 1.0), ("great_peaks", 0.8), ("plateaus", 0.4)],
    other: 0.0,
    sizes: (300, 900),
    radius: (5, 8),
    clears: true,
    sites: None,
};

const GREAT_CANYON: Profile = Profile {
    name: "great_canyon",
    tier: WonderTier::Legendary,
    fantasy: false,
    ground: WonderGround::Land,
    temperature: WARM,
    humidity: DRY,
    max_erosion: 1.0,
    landforms: &[("canyons", 1.0), ("mesas", 0.8), ("plateaus", 0.6)],
    other: 0.0,
    sizes: (400, 1600),
    radius: (5, 8),
    clears: true,
    sites: None,
};

const DRIPSTONE_GROTTOS: Profile = Profile {
    name: "dripstone_grottos",
    tier: WonderTier::Highlight,
    fantasy: false,
    ground: WonderGround::Land,
    temperature: ANY,
    humidity: ANY,
    max_erosion: 1.0,
    landforms: &[
        ("hills", 1.0),
        ("escarpments", 1.0),
        ("mountains", 0.8),
        ("canyons", 0.8),
        ("karst", 0.8),
        ("plateaus", 0.6),
        ("mesas", 0.6),
    ],
    other: 0.0,
    sizes: (8, 40),
    radius: (10, 32),
    clears: true,
    sites: None,
};
