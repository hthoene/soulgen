//! The blocks of the cave wonders, resolved once per world.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Kinds, Spot};

use crate::flora::blocks::block;

/// The six directions in the order of [`Blocks::crystals`]: up, down, north, south, east, west.
pub(super) const FACES: [[i32; 3]; 6] = [
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [1, 0, 0],
    [-1, 0, 0],
];
/// The names of [`FACES`].
const FACE_NAMES: [&str; 6] = ["up", "down", "north", "south", "east", "west"];
/// Index of up and down in [`FACES`].
pub(super) const UP: usize = 0;
pub(super) const DOWN: usize = 1;

/// Rock a lining, a spire or a rim may replace: the stones of caves and their blobs, never ores.
const ROCK: [&str; 14] = [
    "stone",
    "deepslate[axis=y]",
    "granite",
    "diorite",
    "andesite",
    "tuff",
    "calcite",
    "gravel",
    "dirt",
    "smooth_basalt",
    "basalt[axis=y]",
    "blackstone",
    "dripstone_block",
    "amethyst_block",
];

/// A property and the values it takes.
type Property = (&'static str, &'static [&'static str]);

/// Blocks that burn or catch fire from lava, with the properties their states vary by. What
/// structures place (planks, fences, wool) is never touched; lava keeps away from structures.
const FLAMMABLE: [(&str, &[Property]); 13] = [
    ("moss_block", &[]),
    ("moss_carpet", &[]),
    ("spore_blossom", &[]),
    ("azalea", &[]),
    ("flowering_azalea", &[]),
    ("hanging_roots", &[WATERLOGGED]),
    ("cave_vines_plant", &[BERRIES]),
    ("cave_vines", &[BERRIES, ("age", AGES)]),
    (
        "vine",
        &[
            ("east", BOOL),
            ("north", BOOL),
            ("south", BOOL),
            ("up", BOOL),
            ("west", BOOL),
        ],
    ),
    (
        "glow_lichen",
        &[
            ("down", BOOL),
            ("east", BOOL),
            ("north", BOOL),
            ("south", BOOL),
            ("up", BOOL),
            WATERLOGGED,
            ("west", BOOL),
        ],
    ),
    (
        "big_dripleaf",
        &[
            FACING,
            ("tilt", &["none", "unstable", "partial", "full"]),
            WATERLOGGED,
        ],
    ),
    ("big_dripleaf_stem", &[FACING, WATERLOGGED]),
    (
        "small_dripleaf",
        &[FACING, ("half", &["upper", "lower"]), WATERLOGGED],
    ),
];
const BOOL: &[&str] = &["true", "false"];
const WATERLOGGED: Property = ("waterlogged", BOOL);
const BERRIES: Property = ("berries", BOOL);
const FACING: Property = ("facing", &["north", "east", "south", "west"]);
const AGES: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25",
];

/// The blocks of the cave wonders.
#[derive(Debug)]
pub(super) struct Blocks {
    /// What every block placed or read is to the canvas.
    pub(super) kinds: Kinds,
    /// Per block state id: whether it burns.
    flammable: Vec<bool>,
    pub(super) air: BlockId,
    pub(super) water: BlockId,
    pub(super) lava: BlockId,
    pub(super) obsidian: BlockId,
    pub(super) basalt: BlockId,
    pub(super) smooth_basalt: BlockId,
    pub(super) blackstone: BlockId,
    pub(super) magma: BlockId,
    pub(super) amethyst: BlockId,
    pub(super) calcite: BlockId,
    pub(super) tuff: BlockId,
    pub(super) moss: BlockId,
    pub(super) stone: BlockId,
    pub(super) deepslate: BlockId,
    pub(super) diamond: BlockId,
    pub(super) deep_diamond: BlockId,
    pub(super) ice: BlockId,
    pub(super) packed_ice: BlockId,
    pub(super) blue_ice: BlockId,
    pub(super) snow: BlockId,
    /// Small, medium and large amethyst buds and amethyst clusters, by the face they point to
    /// ([`FACES`]).
    pub(super) crystals: [[BlockId; 6]; 4],
    /// Glow lichen on a ceiling and on a floor.
    pub(super) lichen: [BlockId; 2],
    /// Cave vines along a curtain and at its end, without and with glow berries.
    pub(super) vines: [[BlockId; 2]; 2],
    /// Sea pickles in water, by count less one.
    pub(super) pickles: [BlockId; 4],
}

impl Blocks {
    pub(super) fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(r, name, properties);
        let crystal = |name: &str| -> soulgen_core::Result<[BlockId; 6]> {
            let mut out = [BlockId(0); 6];
            for (o, face) in out.iter_mut().zip(FACE_NAMES) {
                *o = b(name, &format!("facing={face},waterlogged=false"))?;
            }
            Ok(out)
        };
        let lichen = |face: &str| {
            let side = |s: &str| if s == face { "true" } else { "false" };
            b(
                "glow_lichen",
                &format!(
                    "down={},east=false,north=false,south=false,up={},waterlogged=false,\
                     west=false",
                    side("down"),
                    side("up")
                ),
            )
        };
        let mut pickles = [BlockId(0); 4];
        for (n, p) in pickles.iter_mut().enumerate() {
            *p = b("sea_pickle", &format!("pickles={},waterlogged=true", n + 1))?;
        }
        let mut blocks = Self {
            kinds: Kinds::default(),
            flammable: Vec::new(),
            air: b("air", "")?,
            water: b("water", "level=0")?,
            lava: b("lava", "level=0")?,
            obsidian: b("obsidian", "")?,
            basalt: b("basalt", "axis=y")?,
            smooth_basalt: b("smooth_basalt", "")?,
            blackstone: b("blackstone", "")?,
            magma: b("magma_block", "")?,
            amethyst: b("amethyst_block", "")?,
            calcite: b("calcite", "")?,
            tuff: b("tuff", "")?,
            moss: b("moss_block", "")?,
            stone: b("stone", "")?,
            deepslate: b("deepslate", "axis=y")?,
            diamond: b("diamond_ore", "")?,
            deep_diamond: b("deepslate_diamond_ore", "")?,
            ice: b("ice", "")?,
            packed_ice: b("packed_ice", "")?,
            blue_ice: b("blue_ice", "")?,
            snow: b("snow_block", "")?,
            crystals: [
                crystal("small_amethyst_bud")?,
                crystal("medium_amethyst_bud")?,
                crystal("large_amethyst_bud")?,
                crystal("amethyst_cluster")?,
            ],
            lichen: [lichen("up")?, lichen("down")?],
            vines: [
                [
                    b("cave_vines_plant", "berries=false")?,
                    b("cave_vines_plant", "berries=true")?,
                ],
                [
                    b("cave_vines", "age=25,berries=false")?,
                    b("cave_vines", "age=25,berries=true")?,
                ],
            ],
            pickles,
        };
        blocks.add_kinds(r)?;
        Ok(blocks)
    }

    /// Fills [`Self::kinds`] and [`Self::flammable`].
    fn add_kinds(&mut self, r: &dyn Resolver) -> soulgen_core::Result<()> {
        let mut kinds = Kinds::default();
        for name in ["air", "cave_air"] {
            kinds.add(block(r, name, "")?, Spot::Air, 0);
        }
        kinds.add(self.water, Spot::Water, 0);
        for name in ROCK {
            let (name, properties) = name
                .strip_suffix(']')
                .and_then(|n| n.split_once('['))
                .unwrap_or((name, ""));
            kinds.add(block(r, name, properties)?, Spot::Rock, 0);
        }
        let decor = self
            .crystals
            .iter()
            .flatten()
            .chain(&self.lichen)
            .chain(self.vines.iter().flatten())
            .chain(&self.pickles);
        for b in decor {
            kinds.add(*b, Spot::Decor, 0);
        }
        for b in [
            self.basalt,
            self.blackstone,
            self.magma,
            self.obsidian,
            self.ice,
            self.packed_ice,
            self.blue_ice,
            self.snow,
        ] {
            kinds.add(b, Spot::Rock, 0);
        }
        for (name, properties) in FLAMMABLE {
            // Moss blocks are ground; everything else of the list grows in the air.
            let spot = if properties.is_empty() && name.ends_with("_block") {
                Spot::Rock
            } else {
                Spot::Decor
            };
            for state in states(properties) {
                let id = block(r, name, &state)?;
                kinds.add(id, spot, 0);
                let i = usize::try_from(id.0).unwrap_or(usize::MAX);
                if i >= self.flammable.len() {
                    self.flammable.resize(i + 1, false);
                }
                if let Some(f) = self.flammable.get_mut(i) {
                    *f = true;
                }
            }
        }
        self.kinds = kinds;
        Ok(())
    }

    /// Whether `b` burns.
    pub(super) fn burns(&self, b: BlockId) -> bool {
        usize::try_from(b.0)
            .ok()
            .and_then(|i| self.flammable.get(i))
            .copied()
            .unwrap_or(false)
    }

    /// Whether `b` is air or something standing in air a lining hangs or sets over (lichen,
    /// vines, buds).
    pub(super) fn is_open(&self, b: BlockId) -> bool {
        matches!(self.kinds.spot(b), Spot::Air | Spot::Decor | Spot::Plant)
    }

    /// A bud or cluster pointing to `face`, its size from `u` in `[0, 1)`: mostly buds.
    pub(super) fn crystal(&self, u: f64, face: usize) -> Option<BlockId> {
        let size = match u {
            u if u < 0.35 => 0,
            u if u < 0.6 => 1,
            u if u < 0.8 => 2,
            _ => 3,
        };
        self.crystals.get(size)?.get(face).copied()
    }
}

/// Every combination of `properties`, as state texts.
fn states(properties: &[Property]) -> Vec<String> {
    let mut out = vec![String::new()];
    for (key, values) in properties {
        out = out
            .iter()
            .flat_map(|s| {
                let sep = if s.is_empty() { "" } else { "," };
                values.iter().map(move |v| format!("{s}{sep}{key}={v}"))
            })
            .collect();
    }
    out
}
