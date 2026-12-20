//! The built-in cavern kinds: where each fits (province, layer, surface) and how much room it
//! takes, by the plan's catalogue (`docs/design/caves.md`, sections 3.2 to 3.5).
//!
//! Most kinds are a [`Profile`]: a weight per province character, the layers they lie in and
//! their proportions. A kind's shape comes with its package: it implements [`CaveKind::build`]
//! in a file of its own (or wraps its profile) and its entry points at it. Adding a kind: its
//! options field in [`CavesConfig`] and one line in [`REGISTRY`].

use soulgen_core::cave::{CaveKind, CaveLayer, CaveTier, Character, ProvinceMix};
use soulgen_core::field::ColumnSample;

use super::{CavesConfig, caverns, highlights, legendary, life, water};
use crate::wonders::KindOptions;

/// One registered kind: its options in the configuration and the kind.
#[derive(Clone, Copy)]
pub(super) struct Entry {
    /// Its options.
    pub(super) options: fn(&CavesConfig) -> &KindOptions,
    /// The kind.
    pub(super) kind: &'static dyn CaveKind,
}

/// Every built-in kind; their indices are the kinds of [`soulgen_core::cave::Cavern`].
pub(super) const REGISTRY: [Entry; 23] = [
    Entry {
        options: |c| &c.great_halls,
        kind: &caverns::GREAT_HALLS,
    },
    Entry {
        options: |c| &c.chasms,
        kind: &caverns::CHASMS,
    },
    Entry {
        options: |c| &c.mountain_halls,
        kind: &caverns::MOUNTAIN_HALLS,
    },
    Entry {
        options: |c| &c.underground_lakes,
        kind: &water::UNDERGROUND_LAKES,
    },
    Entry {
        options: |c| &c.lava_lakes,
        kind: &highlights::LAVA_LAKES,
    },
    Entry {
        options: |c| &c.glow_caverns,
        kind: &highlights::GLOW_CAVERNS,
    },
    Entry {
        options: |c| &c.crystal_caverns,
        kind: &highlights::CRYSTAL_CAVERNS,
    },
    Entry {
        options: |c| &c.mushroom_caverns,
        kind: &life::MUSHROOM_CAVERNS,
    },
    Entry {
        options: |c| &c.dripstone_cathedrals,
        kind: &life::DRIPSTONE_CATHEDRALS,
    },
    Entry {
        options: |c| &c.shafts,
        kind: &caverns::SHAFTS,
    },
    Entry {
        options: |c| &c.karst_galleries,
        kind: &caverns::KARST_GALLERIES,
    },
    Entry {
        options: |c| &c.walk_in_mouths,
        kind: &caverns::WALK_IN_MOUTHS,
    },
    Entry {
        options: |c| &c.sinkholes,
        kind: &caverns::SINKHOLES,
    },
    Entry {
        options: |c| &c.sea_caves,
        kind: &caverns::SEA_CAVES,
    },
    Entry {
        options: |c| &c.underground_sea,
        kind: &legendary::UNDERGROUND_SEA,
    },
    Entry {
        options: |c| &c.abyss,
        kind: &legendary::ABYSS,
    },
    Entry {
        options: |c| &c.hollow_mountain,
        kind: &legendary::HOLLOW_MOUNTAIN,
    },
    Entry {
        options: |c| &c.crystal_heart,
        kind: &legendary::CRYSTAL_HEART,
    },
    Entry {
        options: |c| &c.root_cathedral,
        kind: &legendary::ROOT_CATHEDRAL,
    },
    Entry {
        options: |c| &c.frozen_cathedral,
        kind: &legendary::FROZEN_CATHEDRAL,
    },
    Entry {
        options: |c| &c.magma_chambers,
        kind: &highlights::MAGMA_CHAMBERS,
    },
    Entry {
        options: |c| &c.steam_grottos,
        kind: &highlights::STEAM_GROTTOS,
    },
    Entry {
        options: |c| &c.underground_rivers,
        kind: &water::UNDERGROUND_RIVERS,
    },
];

/// A kind described by its fit and proportions alone.
#[derive(Debug)]
pub(super) struct Profile {
    name: &'static str,
    tier: CaveTier,
    fantasy: bool,
    sizes: (i32, i32),
    layers: &'static [CaveLayer],
    /// Weight per province character, by [`Character::ALL`].
    provinces: [f64; 8],
    /// Landforms it needs above, if any.
    landforms: &'static [&'static str],
    /// Height as a share of its size.
    height: f64,
    /// Radius as a share of its size.
    radius: f64,
}

impl CaveKind for Profile {
    fn name(&self) -> &str {
        self.name
    }

    fn tier(&self) -> CaveTier {
        self.tier
    }

    fn fantasy(&self) -> bool {
        self.fantasy
    }

    fn sizes(&self) -> (i32, i32) {
        self.sizes
    }

    fn layers(&self) -> &[CaveLayer] {
        self.layers
    }

    fn weight(&self, mix: &ProvinceMix, _: &ColumnSample, landform: Option<&str>) -> f64 {
        if !self.landforms.is_empty() && !landform.is_some_and(|l| self.landforms.contains(&l)) {
            return 0.0;
        }
        Character::ALL
            .iter()
            .zip(self.provinces)
            .map(|(&c, w)| f64::from(mix.weight(c)) * w)
            .sum::<f64>()
            .clamp(0.0, 1.0)
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        let size = f64::from(size);
        #[expect(clippy::cast_possible_truncation, reason = "sizes are at most 4096")]
        let r = ((size * self.radius).round() as i32).max(1);
        #[expect(clippy::cast_possible_truncation, reason = "sizes are at most 4096")]
        let h = ((size * self.height * 0.5).round() as i32).max(1);
        (r, h)
    }
}

/// Upper and deep caves.
const MIDDLE: &[CaveLayer] = &[CaveLayer::Upper, CaveLayer::Deep];
/// Deep caves and abyss.
const LOW: &[CaveLayer] = &[CaveLayer::Deep, CaveLayer::Abyss];
/// Raised landforms: the high ones, hills, karst and escarpments.
const RAISED: &[&str] = &[
    "mountains",
    "great_peaks",
    "plateaus",
    "tepuis",
    "mesas",
    "hills",
    "karst",
    "escarpments",
];
/// High landforms.
const MOUNTAINS: &[&str] = &["mountains", "great_peaks", "plateaus", "tepuis", "mesas"];

// Province weights by [`Character::ALL`]: labyrinth, caverns, karst, drowned, volcanic, frozen,
// sandstone, quiet.

/// C1: halls 60–160 blocks across, 25–70 high, in every province but quiet rock.
pub(super) const GREAT_HALLS: Profile = Profile {
    name: "great_halls",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (60, 160),
    layers: MIDDLE,
    provinces: [0.5, 1.0, 0.6, 0.5, 0.5, 0.5, 0.6, 0.0],
    landforms: &[],
    height: 0.45,
    radius: 0.5,
};
/// C2: rifts 150–500 long, 40–90 deep; more in mountains and karst.
pub(super) const CHASMS: Profile = Profile {
    name: "chasms",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (150, 500),
    layers: MIDDLE,
    provinces: [0.15, 0.3, 0.35, 0.1, 0.25, 0.15, 0.2, 0.0],
    landforms: &[],
    height: 0.25,
    radius: 0.5,
};
/// C5: halls inside high mountains with windows to the outside.
pub(super) const MOUNTAIN_HALLS: Profile = Profile {
    name: "mountain_halls",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (50, 120),
    layers: &[CaveLayer::Mouths, CaveLayer::Upper],
    provinces: [0.3, 0.8, 0.4, 0.2, 0.4, 0.4, 0.4, 0.0],
    landforms: MOUNTAINS,
    height: 0.5,
    radius: 0.5,
};
/// C9: still lakes 20–80 across on cavern floors; more in drowned provinces.
pub(super) const UNDERGROUND_LAKES: Profile = Profile {
    name: "underground_lakes",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (20, 80),
    layers: MIDDLE,
    provinces: [0.3, 0.3, 0.5, 1.0, 0.0, 0.3, 0.1, 0.0],
    landforms: &[],
    height: 0.4,
    radius: 0.6,
};
/// C10: rivers 200–800 long in galleries of the upper caves; in karst and drowned provinces.
pub(super) const UNDERGROUND_RIVERS: Profile = Profile {
    name: "underground_rivers",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (200, 800),
    layers: &[CaveLayer::Upper],
    provinces: [0.25, 0.15, 1.0, 1.0, 0.0, 0.15, 0.05, 0.0],
    landforms: &[],
    height: 0.03,
    radius: 0.55,
};
/// C13: lava lakes 20–100 across deep down; in volcanic provinces, rare elsewhere.
pub(super) const LAVA_LAKES: Profile = Profile {
    name: "lava_lakes",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (20, 100),
    layers: &[CaveLayer::Abyss],
    provinces: [0.05, 0.1, 0.0, 0.0, 1.0, 0.0, 0.1, 0.0],
    landforms: &[],
    height: 0.3,
    radius: 0.6,
};
/// C15: halls with a starry ceiling of glow lichen; more in humid and drowned provinces.
pub(super) const GLOW_CAVERNS: Profile = Profile {
    name: "glow_caverns",
    tier: CaveTier::Highlight,
    fantasy: true,
    sizes: (40, 100),
    layers: MIDDLE,
    provinces: [0.3, 0.3, 0.4, 0.6, 0.0, 0.1, 0.1, 0.0],
    landforms: &[],
    height: 0.5,
    radius: 0.5,
};
/// C16: caverns lined with amethyst and calcite; under mountains and in volcanic provinces.
pub(super) const CRYSTAL_CAVERNS: Profile = Profile {
    name: "crystal_caverns",
    tier: CaveTier::Highlight,
    fantasy: true,
    sizes: (30, 80),
    layers: LOW,
    provinces: [0.1, 0.5, 0.2, 0.0, 0.6, 0.2, 0.2, 0.0],
    landforms: &[],
    height: 0.6,
    radius: 0.5,
};
/// C17: halls of giant mushrooms; under dark forests, swamps and mushroom fields.
pub(super) const MUSHROOM_CAVERNS: Profile = Profile {
    name: "mushroom_caverns",
    tier: CaveTier::Highlight,
    fantasy: true,
    sizes: (50, 120),
    layers: MIDDLE,
    provinces: [0.4, 0.4, 0.3, 0.5, 0.0, 0.0, 0.0, 0.0],
    landforms: &[],
    height: 0.4,
    radius: 0.5,
};
/// C19: dripstone caves with giant columns; in karst.
pub(super) const DRIPSTONE_CATHEDRALS: Profile = Profile {
    name: "dripstone_cathedrals",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (40, 100),
    layers: MIDDLE,
    provinces: [0.2, 0.3, 1.0, 0.1, 0.0, 0.0, 0.3, 0.0],
    landforms: &[],
    height: 0.6,
    radius: 0.5,
};
/// C3: vertical pits 20–60 deep linking cave levels; size: the depth.
pub(super) const SHAFTS: Profile = Profile {
    name: "shafts",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (20, 60),
    layers: MIDDLE,
    provinces: [0.4, 0.4, 0.6, 0.2, 0.3, 0.3, 0.3, 0.0],
    landforms: &[],
    height: 1.0,
    radius: 0.2,
};
/// C4: 2–4 stacked levels of galleries in karst; size: the width.
pub(super) const KARST_GALLERIES: Profile = Profile {
    name: "karst_galleries",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (200, 440),
    layers: &[CaveLayer::Upper],
    provinces: [0.3, 0.0, 1.0, 0.3, 0.0, 0.0, 0.0, 0.0],
    landforms: &[],
    height: 0.2,
    radius: 0.5,
};
/// C6: big entrances 8–30 wide in hillsides, cliffs and valley sides; size: the width of the
/// mouth.
pub(super) const WALK_IN_MOUTHS: Profile = Profile {
    name: "walk_in_mouths",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (8, 30),
    layers: &[CaveLayer::Mouths],
    provinces: [0.6, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6, 0.0],
    landforms: &[],
    height: 1.0,
    radius: 1.5,
};
/// C7: collapsed funnels into an upper cave; notables in karst; size: the width.
pub(super) const SINKHOLES: Profile = Profile {
    name: "sinkholes",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (30, 70),
    layers: &[CaveLayer::Mouths],
    provinces: [0.3, 0.3, 1.0, 0.3, 0.3, 0.3, 0.3, 0.0],
    landforms: &[],
    height: 0.8,
    radius: 0.5,
};
/// C8: caves in coastal cliffs at sea level; size: the length. Its package gives it the
/// coast it needs.
pub(super) const SEA_CAVES: Profile = Profile {
    name: "sea_caves",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (30, 80),
    layers: &[CaveLayer::Mouths],
    provinces: [0.0; 8],
    landforms: &[],
    height: 0.3,
    radius: 0.5,
};
/// L1: a cavern 300–600 across with a lake; drowned or cavern provinces, under raised
/// landforms: only high ground holds its dome above the underground structures.
pub(super) const UNDERGROUND_SEA: Profile = Profile {
    name: "underground_sea",
    tier: CaveTier::Legendary,
    fantasy: false,
    sizes: (300, 600),
    layers: &[CaveLayer::Deep],
    provinces: [0.2, 0.8, 0.4, 1.0, 0.1, 0.2, 0.3, 0.1],
    landforms: RAISED,
    height: 0.15,
    radius: 0.5,
};
/// L2: a ragged shaft from a sinkhole down to a lava lake; karst or volcanic. Sited by its
/// lake hall's floor in the abyss layer.
pub(super) const ABYSS: Profile = Profile {
    name: "abyss",
    tier: CaveTier::Legendary,
    fantasy: false,
    sizes: (40, 100),
    layers: &[CaveLayer::Abyss],
    provinces: [0.3, 0.4, 1.0, 0.1, 1.0, 0.2, 0.5, 0.1],
    landforms: &[],
    height: 0.15,
    radius: 0.5,
};
/// L3: a mountain hollowed into one cathedral.
pub(super) const HOLLOW_MOUNTAIN: Profile = Profile {
    name: "hollow_mountain",
    tier: CaveTier::Legendary,
    fantasy: false,
    sizes: (120, 250),
    layers: &[CaveLayer::Mouths, CaveLayer::Upper],
    provinces: [0.5, 1.0, 0.5, 0.3, 0.5, 0.5, 0.5, 0.0],
    landforms: MOUNTAINS,
    height: 0.6,
    radius: 0.5,
};
/// L4: a giant geode cavern 80–120 across; only below cavern countries and volcanic land, so
/// it does not fill the cells where no other legendary fits.
pub(super) const CRYSTAL_HEART: Profile = Profile {
    name: "crystal_heart",
    tier: CaveTier::Legendary,
    fantasy: true,
    sizes: (80, 120),
    layers: &[CaveLayer::Deep],
    provinces: [0.0, 0.8, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
    landforms: &[],
    height: 0.8,
    radius: 0.5,
};
/// L5: a lush cavern below the world tree. Only where the world tree stands: the plan sites it
/// under every world tree, never in the grid's cells.
pub(super) const ROOT_CATHEDRAL: Profile = Profile {
    name: "root_cathedral",
    tier: CaveTier::Legendary,
    fantasy: true,
    sizes: (60, 120),
    layers: &[CaveLayer::Upper],
    provinces: [0.0; 8],
    landforms: &[],
    height: 0.5,
    radius: 0.5,
};
/// L6: an ice cavern under peaks or glaciers; frozen provinces.
pub(super) const FROZEN_CATHEDRAL: Profile = Profile {
    name: "frozen_cathedral",
    tier: CaveTier::Legendary,
    fantasy: false,
    sizes: (80, 160),
    layers: MIDDLE,
    provinces: [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    landforms: &[],
    height: 0.5,
    radius: 0.5,
};
pub(super) const MAGMA_CHAMBERS: Profile = Profile {
    name: "magma_chambers",
    tier: CaveTier::Highlight,
    fantasy: false,
    sizes: (24, 70),
    layers: LOW,
    provinces: [0.0, 0.0, 0.0, 0.0, 0.8, 0.0, 0.0, 0.0],
    landforms: &[],
    height: 0.45,
    radius: 0.5,
};
pub(super) const STEAM_GROTTOS: Profile = Profile {
    name: "steam_grottos",
    tier: CaveTier::Highlight,
    fantasy: true,
    sizes: (30, 60),
    layers: MIDDLE,
    provinces: [0.0, 0.1, 0.1, 0.1, 0.9, 0.0, 0.0, 0.0],
    landforms: &[],
    height: 0.5,
    radius: 0.5,
};
