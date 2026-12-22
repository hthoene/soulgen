//! The roles and values of the cave plan (`docs/design/caves.md`, section 2, "The cave plan").
//!
//! The plan says what lies underground: provinces of one character each ([`Character`],
//! blended into a [`ProvinceMix`]), caverns sited in the cells of the wonder grid ([`Cavern`])
//! and the depth layers they lie in ([`CaveLayer`], counted from the dimension by [`Depths`]).
//! Each kind of cavern ([`CaveKind`]) says where it fits and builds its shape
//! ([`CavernShape`]); the steps that carve, fill and dress the caves ask the plan for the
//! caverns reaching their area.

use std::fmt;
use std::sync::Arc;

use crate::field::{ColumnSample, WorldModel};

/// The tier of a cavern: how rare and how big.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaveTier {
    /// About every 500 blocks across the map: great halls, chasms, crystal caverns.
    Highlight,
    /// About one per 36 km²: the underground sea, the abyss, the crystal heart.
    Legendary,
}

/// A depth layer: what a caver finds where (section 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CaveLayer {
    /// From the surface down to [`Depths::mouth_blocks`] below it: mouths, sinkholes, grottos.
    Mouths,
    /// Below the mouths down to the deep caves: galleries, lakes, gardens.
    Upper,
    /// Above the abyss: great halls, chasms, crystal and glow caverns.
    Deep,
    /// The lowest blocks of the dimension: lava lakes, deep dark expanses.
    Abyss,
}

impl CaveLayer {
    /// Every layer, from the top down.
    pub const ALL: [Self; 4] = [Self::Mouths, Self::Upper, Self::Deep, Self::Abyss];

    /// Its name in maps and the configuration.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mouths => "mouths",
            Self::Upper => "upper",
            Self::Deep => "deep",
            Self::Abyss => "abyss",
        }
    }
}

/// The vertical frame of a dimension's underground: where its layers lie. Counted from the
/// dimension's minimum and its surface, never from fixed Overworld heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Depths {
    /// The lowest block of the dimension.
    pub min_y: i32,
    /// Its sea level: where the surface lies for a cavern sited without the ground.
    pub sea_level: i32,
    /// Blocks of the abyss above the minimum.
    pub abyss_blocks: i32,
    /// Blocks of the deep caves above the abyss.
    pub deep_blocks: i32,
    /// Blocks of the mouths below the surface.
    pub mouth_blocks: i32,
}

impl Depths {
    /// The lowest and highest block Y of `layer` below a surface at `surface`. Where the
    /// surface lies low, the upper layers shrink to nothing above the deep caves.
    pub fn range(&self, layer: CaveLayer, surface: i32) -> (i32, i32) {
        let abyss = self.min_y + self.abyss_blocks;
        let deep = abyss + self.deep_blocks;
        let mouths = (surface - self.mouth_blocks).max(deep);
        match layer {
            CaveLayer::Abyss => (self.min_y, abyss - 1),
            CaveLayer::Deep => (abyss, deep - 1),
            CaveLayer::Upper => (deep, (mouths - 1).max(deep)),
            CaveLayer::Mouths => (mouths, surface.max(mouths)),
        }
    }

    /// The layer of block Y `y` below a surface at `surface`.
    pub fn layer(&self, y: i32, surface: i32) -> CaveLayer {
        CaveLayer::ALL
            .into_iter()
            .find(|&l| y >= self.range(l, surface).0)
            .unwrap_or(CaveLayer::Abyss)
    }
}

/// The character of a cave province (section 3.1, R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Character {
    /// Winding passages, many junctions, few halls.
    Labyrinth,
    /// Big rooms, few noodles, highlight caverns more often.
    Caverns,
    /// Stacked galleries, dripstone, sinkholes.
    Karst,
    /// A regional water table; galleries below it under water.
    Drowned,
    /// Lava lakes deep down, basalt, magma, sulfur caves.
    Volcanic,
    /// Ice caves, frozen lakes and falls.
    Frozen,
    /// Dry, banded sandstone and terracotta walls.
    Sandstone,
    /// Few caves: long quiet stretches for mining.
    Quiet,
}

impl Character {
    /// Every character, in the order of [`ProvinceMix::weights`].
    pub const ALL: [Self; 8] = [
        Self::Labyrinth,
        Self::Caverns,
        Self::Karst,
        Self::Drowned,
        Self::Volcanic,
        Self::Frozen,
        Self::Sandstone,
        Self::Quiet,
    ];

    /// Its name in maps and the configuration.
    pub fn name(self) -> &'static str {
        match self {
            Self::Labyrinth => "labyrinth",
            Self::Caverns => "caverns",
            Self::Karst => "karst",
            Self::Drowned => "drowned",
            Self::Volcanic => "volcanic",
            Self::Frozen => "frozen",
            Self::Sandstone => "sandstone",
            Self::Quiet => "quiet",
        }
    }
}

/// The provinces at one column, blended over their borders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProvinceMix {
    /// The share of each character, by [`Character::ALL`]; they sum to 1.
    pub weights: [f32; 8],
    /// How far the provinces move the caves away from Vanilla's mix: `0` not at all, `1` fully.
    pub strength: f32,
}

impl ProvinceMix {
    /// The share of `character`.
    pub fn weight(&self, character: Character) -> f32 {
        self.weights[character as usize]
    }

    /// The character with the largest share.
    pub fn dominant(&self) -> Character {
        let mut best = Character::Quiet;
        let mut most = f32::NEG_INFINITY;
        for c in Character::ALL {
            if self.weight(c) > most {
                most = self.weight(c);
                best = c;
            }
        }
        best
    }
}

/// One cavern of the plan: what, where and how big.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cavern {
    /// Its kind, as an index into the plan's registry.
    pub kind: u16,
    /// Its tier.
    pub tier: CaveTier,
    /// Block X of its centre.
    pub x: i32,
    /// Block Y of its centre.
    pub y: i32,
    /// Block Z of its centre.
    pub z: i32,
    /// Its size in blocks (what is measured depends on the kind).
    pub size: i32,
    /// Its horizontal radius in blocks.
    pub radius: i32,
    /// Half its height in blocks.
    pub half_height: i32,
    /// The direction of its long axis, in radians.
    pub angle: f32,
    /// The layer of its centre.
    pub layer: CaveLayer,
    /// The character of the province at its centre.
    pub character: Character,
    /// Everything else random about it comes from here.
    pub seed: u64,
}

impl Cavern {
    /// Its box from its radius and height: `[x0, y0, z0, x1, y1, z1]`, inclusive.
    pub fn bounds(&self) -> [i32; 6] {
        [
            self.x - self.radius,
            self.y - self.half_height,
            self.z - self.radius,
            self.x + self.radius,
            self.y + self.half_height,
            self.z + self.radius,
        ]
    }
}

/// The shape of one sited cavern, built once with the world model ([`CaveKind::build`]).
/// Values are distances in blocks with the density's sign: `carve` below `0` is air, `fill`
/// above `0` is rock. The defaults pass the caves through unchanged.
pub trait CavernShape: Send + Sync + fmt::Debug {
    /// The box everything of it lies in, `[x0, y0, z0, x1, y1, z1]` inclusive, passages and
    /// openings included.
    fn bounds(&self) -> [i32; 6];
    /// How far `(x, y, z)` lies outside its air: below `0` inside.
    fn carve(&self, _x: f64, _y: f64, _z: f64) -> f32 {
        f32::INFINITY
    }
    /// How far `(x, y, z)` lies inside its added rock (columns, bridges): above `0` inside.
    fn fill(&self, _x: f64, _y: f64, _z: f64) -> f32 {
        f32::NEG_INFINITY
    }
    /// Its floor and ceiling Y in the column at `(x, z)`, if it has air there.
    fn span(&self, _x: f64, _z: f64) -> Option<(f32, f32)> {
        None
    }
    /// Whether the aquifers keep out of it; its own water comes from its package. Otherwise they
    /// fill it as they fill the host's caves.
    fn dry(&self) -> bool {
        true
    }
    /// Adds boxes to `out` that together hold all its air, tighter than [`Self::bounds`]
    /// (one per part, a long passage in pieces): what keeps clear of structures.
    fn boxes(&self, out: &mut Vec<[i32; 6]>) {
        out.push(self.bounds());
    }
    /// Adds where it opens to the sky (light shafts, mouths, sinkholes) to `out`.
    fn openings(&self, _out: &mut Vec<Opening>) {}
    /// The pool its floor holds in the column at `(x, z)` (a lake of water or lava): the Y of
    /// its lowest liquid block and of its surface block, if it has one there.
    fn pool(&self, _x: f64, _z: f64) -> Option<(f32, f32)> {
        None
    }
    /// Whether its pools hold lava; otherwise water.
    fn lava(&self) -> bool {
        false
    }
    /// Adds the falls pouring into its pools from the roof to `out`.
    fn falls(&self, _out: &mut Vec<Fall>) {}
}

/// A narrow fall of water into a cavern's pool: a source set into the roof straight above the
/// pool at `(x, z)` (its first solid block above the water), falling one block wide into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fall {
    /// Block X of its column.
    pub x: i32,
    /// Block Z of its column.
    pub z: i32,
}

/// Where a cavern opens to the sky: a light shaft, a mouth, a sinkhole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    /// Block X of its middle.
    pub x: i32,
    /// Block Z of its middle.
    pub z: i32,
    /// Its radius in blocks.
    pub radius: i32,
    /// Block Y of the ground at its middle.
    pub y: i32,
}

/// A cavern whose kind has no shape yet: its box only, carving nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unshaped(pub [i32; 6]);

impl CavernShape for Unshaped {
    fn bounds(&self) -> [i32; 6] {
        self.0
    }
}

/// One kind of cavern (great halls, chasms, the underground sea, ...): where it fits, how much
/// room it takes and its shape. The cave plan sites caverns of every kind of a world.
pub trait CaveKind: Send + Sync + fmt::Debug {
    /// The kind's name in maps and the configuration (`great_halls`).
    fn name(&self) -> &str;
    /// The tier whose cells it lies in.
    fn tier(&self) -> CaveTier;
    /// Whether it is a fantasy element, scaled by the fantasy intensity and switched off with
    /// it, or a natural one, which the calm preset keeps.
    fn fantasy(&self) -> bool;
    /// The smallest and largest size it may have, in blocks.
    fn sizes(&self) -> (i32, i32);
    /// The layers its centre may lie in.
    fn layers(&self) -> &[CaveLayer];
    /// How well it fits at a candidate in the provinces `mix` below the column `column` on
    /// landform `landform`, `0..=1`: `0` never there.
    fn weight(&self, mix: &ProvinceMix, column: &ColumnSample, landform: Option<&str>) -> f64;
    /// The horizontal radius and half the height of a cavern of `size` blocks.
    fn extent(&self, size: i32) -> (i32, i32);
    /// How far its shape may reach beyond its radius (passages, ramps, openings), in blocks.
    fn reach(&self) -> i32 {
        0
    }
    /// Its shape at `cavern` on `model`; `None` when it finds no room there.
    fn build(&self, cavern: &Cavern, _model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        Some(Arc::new(Unshaped(cavern.bounds())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERWORLD: Depths = Depths {
        min_y: -64,
        sea_level: 63,
        abyss_blocks: 24,
        deep_blocks: 40,
        mouth_blocks: 20,
    };

    #[test]
    fn layers_follow_the_dimension_and_the_surface() {
        assert_eq!(OVERWORLD.range(CaveLayer::Abyss, 80), (-64, -41));
        assert_eq!(OVERWORLD.range(CaveLayer::Deep, 80), (-40, -1));
        assert_eq!(OVERWORLD.range(CaveLayer::Upper, 80), (0, 59));
        assert_eq!(OVERWORLD.range(CaveLayer::Mouths, 80), (60, 80));
        assert_eq!(OVERWORLD.layer(-50, 80), CaveLayer::Abyss);
        assert_eq!(OVERWORLD.layer(30, 80), CaveLayer::Upper);
        assert_eq!(OVERWORLD.layer(70, 80), CaveLayer::Mouths);
        let nether = Depths {
            min_y: 0,
            sea_level: 32,
            ..OVERWORLD
        };
        assert_eq!(nether.range(CaveLayer::Deep, 100), (24, 63));
        // A low surface leaves no upper layer.
        assert_eq!(OVERWORLD.range(CaveLayer::Upper, 10), (0, 0));
    }
}
