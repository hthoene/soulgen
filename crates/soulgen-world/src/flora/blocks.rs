//! The blocks of trees: what trees see around them ([`kinds`]) and the block states species
//! place ([`Wood`], [`Decor`]), resolved once per world.

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::tree::{Kinds, Spot};

/// Every kind of wood with logs, by log name; leaves are listed apart (azalea trees grow oak
/// logs, poplars have three colours).
const LOGS: [&str; 10] = [
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
    "poplar",
];

/// Every kind of leaves.
const LEAVES: [&str; 14] = [
    "oak",
    "spruce",
    "birch",
    "jungle",
    "acacia",
    "dark_oak",
    "mangrove",
    "cherry",
    "pale_oak",
    "azalea",
    "flowering_azalea",
    "yellow_poplar",
    "orange_poplar",
    "red_poplar",
];

/// Low plants a tree may grow over (without properties: their default state).
const PLANTS: [&str; 27] = [
    "sugar_cane",
    "lily_pad",
    "azalea",
    "flowering_azalea",
    "sweet_berry_bush",
    "short_grass",
    "fern",
    "dead_bush",
    "bush",
    "firefly_bush",
    "short_dry_grass",
    "tall_dry_grass",
    "dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "azure_bluet",
    "red_tulip",
    "orange_tulip",
    "white_tulip",
    "pink_tulip",
    "oxeye_daisy",
    "cornflower",
    "lily_of_the_valley",
    "open_eyeblossom",
    "closed_eyeblossom",
    "red_shrub",
];

/// What lies on the ground and is placed as a decoration as well: every block placed with
/// [`Layer::Decor`](soulgen_core::tree::Layer::Decor) must be a decoration, else which of two
/// decorations stays would depend on the order of placing.
const GROUND_DECOR: [&str; 4] = [
    "brown_mushroom",
    "red_mushroom",
    "moss_carpet",
    "pale_moss_carpet",
];

/// What the dressing of cliffs ([`crate::nature`]) hangs and sets: decorations, so that trees
/// meet them the same way in any order.
const CLIFF_DECOR: [&str; 5] = [
    "minecraft:cave_vines[age=25,berries=false]",
    "minecraft:cave_vines[age=25,berries=true]",
    "minecraft:cave_vines_plant[berries=false]",
    "minecraft:cave_vines_plant[berries=true]",
    "minecraft:big_dripleaf[facing=north,tilt=none,waterlogged=false]",
];

/// Tall plants (both halves count as plants).
const TALL_PLANTS: [&str; 6] = [
    "tall_grass",
    "large_fern",
    "sunflower",
    "lilac",
    "rose_bush",
    "peony",
];

/// Soil trees root in.
const SOIL: [&str; 3] = ["coarse_dirt", "moss_block", "pale_moss_block"];

/// Soil trees also make (under trunks, around giants, along roots).
const GROWN_SOIL: [&str; 2] = ["dirt", "rooted_dirt"];

/// The four horizontal directions in the order of [`Side`] (`north`, `east`, `south`, `west`).
pub(crate) const SIDES: [&str; 4] = ["north", "east", "south", "west"];

/// The state text of a block: `minecraft:<name>` and its properties, if any.
pub(crate) fn state(name: &str, properties: &str) -> String {
    if properties.is_empty() {
        format!("minecraft:{name}")
    } else {
        format!("minecraft:{name}[{properties}]")
    }
}

/// Resolves the state text of [`state`].
pub(crate) fn block(resolver: &dyn Resolver, name: &str, properties: &str) -> Result<BlockId> {
    resolver.block(&state(name, properties))
}

/// The state of leaves `name` at `distance` from a log, decaying when cut off (not persistent).
fn leaves_state(name: &str, distance: u8) -> String {
    state(
        &format!("{name}_leaves"),
        &format!("distance={distance},persistent=false,waterlogged=false"),
    )
}

/// Hard ground trees root on without changing it.
const ROCKS: [&str; 10] = [
    "stone",
    "granite",
    "diorite",
    "andesite",
    "tuff",
    "calcite",
    "snow_block",
    "ice",
    "packed_ice",
    "terracotta",
];

/// The states of low plants beyond their default: grown sweet berry bushes, carpets of petals.
fn plant_states() -> impl Iterator<Item = String> {
    let berries = (1..=3).map(|age| state("sweet_berry_bush", &format!("age={age}")));
    let petals = ["pink_petals", "wildflowers"].into_iter().flat_map(|name| {
        SIDES.into_iter().flat_map(move |facing| {
            (1..=4)
                .map(move |amount| state(name, &format!("facing={facing},flower_amount={amount}")))
        })
    });
    berries.chain(petals)
}

/// What every block state that matters to trees is. Everything else counts as
/// [`Spot::Other`], which trees neither root in nor replace.
pub(crate) fn kinds(resolver: &dyn Resolver) -> Result<Kinds> {
    let mut kinds = Kinds::default();
    let mut add = |text: String, spot: Spot, distance: u8| -> Result<()> {
        kinds.add(resolver.block(&text)?, spot, distance);
        Ok(())
    };
    for name in ["air", "cave_air", "void_air"] {
        add(state(name, ""), Spot::Air, 0)?;
    }
    for name in PLANTS {
        add(state(name, ""), Spot::Plant, 0)?;
    }
    for text in plant_states() {
        add(text, Spot::Plant, 0)?;
    }
    for name in TALL_PLANTS {
        for half in ["upper", "lower"] {
            add(state(name, &format!("half={half}")), Spot::Plant, 0)?;
        }
    }
    for name in GROUND_DECOR {
        add(state(name, ""), Spot::Decor, 0)?;
    }
    for layers in 1..=8 {
        add(state("snow", &format!("layers={layers}")), Spot::Decor, 0)?;
    }
    for text in CLIFF_DECOR {
        add(text.into(), Spot::Decor, 0)?;
    }
    for level in 0..16 {
        add(state("water", &format!("level={level}")), Spot::Water, 0)?;
    }
    for snowy in ["false", "true"] {
        let properties = format!("snowy={snowy}");
        add(state("grass_block", &properties), Spot::Soil, 0)?;
        add(state("mycelium", &properties), Spot::Soil, 0)?;
        add(state("podzol", &properties), Spot::Soil, Kinds::GROWN)?;
    }
    for name in SOIL {
        add(state(name, ""), Spot::Soil, 0)?;
    }
    for name in GROWN_SOIL {
        add(state(name, ""), Spot::Soil, Kinds::GROWN)?;
    }
    add(state("mud", ""), Spot::Mud, 0)?;
    add(state("clay", ""), Spot::Mud, 0)?;
    for name in ["sand", "red_sand", "gravel"] {
        add(state(name, ""), Spot::Sand, 0)?;
    }
    for name in ROCKS {
        add(state(name, ""), Spot::Rock, 0)?;
    }
    add(state("deepslate", "axis=y"), Spot::Rock, 0)?;
    for axis in ["x", "y", "z"] {
        for name in LOGS {
            add(
                state(&format!("{name}_log"), &format!("axis={axis}")),
                Spot::Log,
                0,
            )?;
        }
        add(
            state("muddy_mangrove_roots", &format!("axis={axis}")),
            Spot::Mud,
            0,
        )?;
    }
    for waterlogged in ["false", "true"] {
        let properties = format!("waterlogged={waterlogged}");
        add(state("mangrove_roots", &properties), Spot::Log, 0)?;
        add(state("hanging_roots", &properties), Spot::Decor, 0)?;
    }
    for name in [
        "mushroom_stem",
        "brown_mushroom_block",
        "red_mushroom_block",
    ] {
        add(state(name, ""), Spot::Log, 0)?;
    }
    add(Heart::state(), Spot::Log, Kinds::GROWN)?;
    for name in LEAVES {
        for distance in 1..=7 {
            add(leaves_state(name, distance), Spot::Leaves, distance)?;
            for (persistent, waterlogged) in
                [("true", "false"), ("false", "true"), ("true", "true")]
            {
                let properties = format!(
                    "distance={distance},persistent={persistent},waterlogged={waterlogged}"
                );
                add(
                    state(&format!("{name}_leaves"), &properties),
                    Spot::Leaves,
                    distance,
                )?;
            }
        }
    }
    for text in Decor::states() {
        add(text, Spot::Decor, 0)?;
    }
    Ok(kinds)
}

/// The blocks of one kind of wood: logs by axis and leaves by distance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wood {
    /// Logs along X, Y and Z.
    pub(crate) log: [BlockId; 3],
    /// Leaves at distance 1..=6 from a log (index 0..=5).
    pub(crate) leaves: [BlockId; 6],
}

impl Wood {
    /// The wood of `<log>_log` with `<leaves>_leaves`.
    pub(crate) fn new(resolver: &dyn Resolver, log: &str, leaves: &str) -> Result<Self> {
        let log_name = format!("{log}_log");
        Ok(Self {
            log: [
                block(resolver, &log_name, "axis=x")?,
                block(resolver, &log_name, "axis=y")?,
                block(resolver, &log_name, "axis=z")?,
            ],
            leaves: [
                resolver.block(&leaves_state(leaves, 1))?,
                resolver.block(&leaves_state(leaves, 2))?,
                resolver.block(&leaves_state(leaves, 3))?,
                resolver.block(&leaves_state(leaves, 4))?,
                resolver.block(&leaves_state(leaves, 5))?,
                resolver.block(&leaves_state(leaves, 6))?,
            ],
        })
    }

    /// The same logs with other leaves.
    pub(crate) fn with_leaves(self, other: &Self) -> Self {
        Self {
            leaves: other.leaves,
            ..self
        }
    }
}

/// A vine with the sides of `bits` set: east 1, north 2, south 4, up 8, west 16.
fn vine_state(bits: u8) -> String {
    let on = |bit: u8| if bits & bit != 0 { "true" } else { "false" };
    state(
        "vine",
        &format!(
            "east={},north={},south={},up={},west={}",
            on(1),
            on(2),
            on(4),
            on(8),
            on(16)
        ),
    )
}

/// The creaking heart pale oaks hide in their trunk: dormant, generated naturally.
#[derive(Debug)]
pub(crate) struct Heart;

impl Heart {
    pub(crate) fn state() -> String {
        state(
            "creaking_heart",
            "axis=y,creaking_heart_state=dormant,natural=true",
        )
    }
}

/// The decorations trees carry, each by its attachment.
#[derive(Debug, Clone)]
pub(crate) struct Decor {
    /// Vines attached to the block on their north, east, south and west side.
    pub(crate) vine: [BlockId; 4],
    /// Cocoa by the side its log is on and by age (0..=2).
    pub(crate) cocoa: [[BlockId; 3]; 4],
    /// Bee nests opening to the north, east, south and west.
    pub(crate) bee_nest: [BlockId; 4],
    /// Shelf mushrooms on the north, east, south and west face of a log (attached to the log
    /// on the opposite side).
    pub(crate) shelf_mushroom: [BlockId; 4],
    /// Leaf litter by facing and amount (index `facing * 4 + amount - 1`).
    pub(crate) leaf_litter: [BlockId; 16],
    /// Red and brown mushrooms.
    pub(crate) mushrooms: [BlockId; 2],
    /// Hanging mangrove propagules by age (0..=4).
    pub(crate) propagule: [BlockId; 5],
    pub(crate) moss_carpet: BlockId,
    pub(crate) pale_moss_carpet: BlockId,
    /// Pale hanging moss: its tip and the part above.
    pub(crate) pale_hanging_moss: [BlockId; 2],
    pub(crate) hanging_roots: BlockId,
}

impl Decor {
    /// Every decoration state, as [`kinds`] lists them.
    fn states() -> Vec<String> {
        let mut out = Vec::new();
        for bits in 0..32_u8 {
            out.push(vine_state(bits));
        }
        for side in SIDES {
            for age in 0..3 {
                out.push(state("cocoa", &format!("age={age},facing={side}")));
            }
            for honey in 0..6 {
                out.push(state(
                    "bee_nest",
                    &format!("facing={side},honey_level={honey}"),
                ));
            }
            for age in 0..2 {
                out.push(state("shelf_mushroom", &format!("age={age},facing={side}")));
            }
            for amount in 1..=4 {
                out.push(state(
                    "leaf_litter",
                    &format!("facing={side},segment_amount={amount}"),
                ));
            }
        }
        for age in 0..5 {
            for waterlogged in ["false", "true"] {
                out.push(state(
                    "mangrove_propagule",
                    &format!("age={age},hanging=true,stage=0,waterlogged={waterlogged}"),
                ));
            }
        }
        for tip in ["true", "false"] {
            out.push(state("pale_hanging_moss", &format!("tip={tip}")));
        }
        out
    }

    pub(crate) fn new(resolver: &dyn Resolver) -> Result<Self> {
        let by_side = |name: &str, properties: &dyn Fn(&str) -> String| -> Result<[BlockId; 4]> {
            let mut out = [BlockId(0); 4];
            for (o, side) in out.iter_mut().zip(SIDES) {
                *o = block(resolver, name, &properties(side))?;
            }
            Ok(out)
        };
        // Vine property bits: east 1, north 2, south 4, west 16 (alphabetical, as `vine_state`).
        let mut vine = [BlockId(0); 4];
        for (v, bit) in vine.iter_mut().zip([2, 1, 4, 16]) {
            *v = resolver.block(&vine_state(bit))?;
        }
        let mut cocoa = [[BlockId(0); 3]; 4];
        for (row, side) in cocoa.iter_mut().zip(SIDES) {
            for (age, c) in row.iter_mut().enumerate() {
                *c = block(resolver, "cocoa", &format!("age={age},facing={side}"))?;
            }
        }
        let mut leaf_litter = [BlockId(0); 16];
        for (i, l) in leaf_litter.iter_mut().enumerate() {
            let (side, amount) = (SIDES[i / 4], i % 4 + 1);
            *l = block(
                resolver,
                "leaf_litter",
                &format!("facing={side},segment_amount={amount}"),
            )?;
        }
        let mut propagule = [BlockId(0); 5];
        for (age, p) in propagule.iter_mut().enumerate() {
            *p = block(
                resolver,
                "mangrove_propagule",
                &format!("age={age},hanging=true,stage=0,waterlogged=false"),
            )?;
        }
        Ok(Self {
            vine,
            cocoa,
            bee_nest: by_side("bee_nest", &|side| format!("facing={side},honey_level=0"))?,
            shelf_mushroom: by_side("shelf_mushroom", &|side| format!("age=0,facing={side}"))?,
            leaf_litter,
            mushrooms: [
                block(resolver, "red_mushroom", "")?,
                block(resolver, "brown_mushroom", "")?,
            ],
            propagule,
            moss_carpet: block(resolver, "moss_carpet", "")?,
            pale_moss_carpet: block(resolver, "pale_moss_carpet", "")?,
            pale_hanging_moss: [
                block(resolver, "pale_hanging_moss", "tip=true")?,
                block(resolver, "pale_hanging_moss", "tip=false")?,
            ],
            hanging_roots: block(resolver, "hanging_roots", "waterlogged=false")?,
        })
    }
}
