//! Caves: the cave plan, the one place that knows what lies underground
//! (`docs/design/caves.md`, sections 2 "The cave plan", 5 and 6).
//!
//! - **Provinces** ([`provinces`]): a warped, jittered map of regions of 1.5–3 km, each of one
//!   character drawn from the surface above and a share of randomness, blending over their
//!   borders ([`CavePlan::province`]).
//! - **Cells**: the wonder grid ([`WonderGrid`]) with cells of 512 blocks for highlight
//!   caverns and of 6 km for legendary ones, jittered, with richer and quieter regions and
//!   clusters. A candidate takes a kind drawn by how well each fits its province, the layer it
//!   lies in and the surface above ([`CaveKind`], registered in [`kinds`]), with random size,
//!   depth and orientation; no kind lies in two neighbouring cells (of two neighbours, the one
//!   of the lower parity class chooses first, so the plan is a pure function whichever area
//!   asks first).
//! - **Underground sites** ([`underground`]): caverns keep `structure_clearance_blocks` from
//!   every candidate of a trial chamber, ancient city or stronghold; where the drawn spot has
//!   no room, a candidate tries a few spots nearby. The spawn search keeps
//!   `spawn_clearance_blocks` from every cavern ([`Caves::spawn`]).
//! - **Depth layers** ([`Depths`]) count from the dimension's minimum and its surface.
//!
//! Steps ask [`CavePlan::caves_in`] for the caverns reaching their area; an area without any
//! costs a few cache lookups. Nothing here carves: the shapes come with each kind's package.

pub mod biomes;
mod caverns;
pub mod character;
mod density;
mod highlights;
mod kinds;
mod legendary;
mod life;
mod materials;
mod provinces;
mod underground;
mod water;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::cave::{
    CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, Character, Depths, ProvinceMix,
};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::seed::WorldSeed;
use soulgen_core::wonder_grid::{Candidate, WonderGrid};
use soulgen_noise::hash::{self, mix64};

use crate::cave_life::DressingOptions;
use crate::fantasy::FantasyConfig;
use crate::wonders::{KindOptions, Siting, TierOptions, Wonder};
use provinces::{CLIMATE, Provinces, pick};
use underground::Underground;

use biomes::CaveBiomesOptions;

pub(crate) use density::densities;
pub use materials::CaveLinings;
pub use provinces::ProvincesOptions;

/// Kinds a candidate tries per spot.
const TRIES: u64 = 3;
/// Spots a highlight candidate tries: its own and others within half a cell (trial chambers
/// lie every 544 blocks in the depth of most caverns; the room between them is narrow).
const SPOTS: u64 = 12;
/// Spots a legendary candidate tries.
const LEGENDARY_SPOTS: u64 = 16;
/// The nearest two legendary caverns of a kind lie: never side by side.
const LEGENDARY_APART: f64 = 4096.0;
/// The fields telling whether a spot lies on dry land.
const GROUND: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel]);
/// Cells of the highlight tier kept.
const HIGHLIGHT_CACHE: usize = 1024;
/// Cells of the legendary tier kept.
const LEGENDARY_CACHE: usize = 64;
/// The 8 neighbouring cells.
const NEIGHBOURS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];
/// Blocks a cavern keeps above the dimension's minimum.
const FLOOR_BLOCKS: i32 = 4;
/// Salts of a candidate's draws.
const ACCEPT: u64 = 0xacce;
const PICK: u64 = 0x91c4;
const SPOT: u64 = 0x5907;
const FALLBACK: u64 = 0xfa11;
const LAYER: u64 = 0x1a7e;
const DEPTH: u64 = 0xde97;
const ANGLE: u64 = 0xa961;
const ANCHOR: u64 = 0x7ee5;
const SIZE: u64 = 0x512e;
/// Root cathedrals kept.
const ANCHORED_CACHE: usize = 64;
/// Draws a root cathedral tries under its tree, each smaller than the last.
const ANCHOR_TRIES: u32 = 4;

/// A kind's options whose shape is built: on, `frequency` as tuned.
const fn built(min_size: i32, max_size: i32, frequency: f64) -> KindOptions {
    KindOptions {
        enabled: true,
        frequency,
        min_size,
        max_size,
    }
}

soulgen_config::options! {
    /// The depth layers, counted from the dimension's minimum and its surface.
    pub struct LayerOptions {
        /// Blocks of the abyss above the dimension's minimum (Overworld: Y −64 to −41).
        pub abyss_blocks: i32 = 24, 1..=512;
        /// Blocks of the deep caves above the abyss (Overworld: Y −40 to −1).
        pub deep_blocks: i32 = 40, 1..=512;
        /// Blocks of the mouths below the surface; the upper caves lie between them and the
        /// deep caves.
        pub mouth_blocks: i32 = 20, 1..=256;
    }
}

soulgen_config::options! {
    /// Caves: the cave plan's provinces, caverns and their kinds. Kinds whose shapes are still
    /// to come are off; switched on, they already show on the cave map.
    pub struct CavesConfig {
        /// Whether SoulGen plans caves at all; off, the underground is Vanilla's (the
        /// `vanilla_caves` preset).
        pub enabled: bool = true;
        /// How often cave highlights appear, as a factor on every kind's frequency: 0 none, 1
        /// as tuned, 2 twice as often.
        pub intensity: f64 = 1.0, 0.0..=2.0;
        /// The cave air the provinces aim at, against Vanilla's: 1 as much.
        pub volume: f64 = 1.0, 0.5..=1.5;
        /// Blocks every cavern keeps from the spawn.
        pub spawn_clearance_blocks: i32 = 200, 0..=4096;
        /// Blocks every cavern keeps from the candidates of trial chambers, ancient cities and
        /// strongholds.
        pub structure_clearance_blocks: i32 = 24, 0..=512;
        /// Whether diamond ore that caverns lay bare turns back into its stone, so exposed
        /// diamonds stay as rare as the ore settings make them (at most half Vanilla's by
        /// default). Ore inside the rock stays.
        pub hide_exposed_diamonds: bool = true;
        /// The depth layers.
        pub layers: LayerOptions = LayerOptions::default();
        /// The provinces.
        pub provinces: ProvincesOptions = ProvincesOptions::default();
        /// The cave biomes below the provinces.
        pub biomes: CaveBiomesOptions = CaveBiomesOptions::default();
        /// Whether sandstone, volcanic and frozen provinces line their caves with their own
        /// rock (sandstone or banded terracotta, basalt and tuff, packed ice); off, the caves
        /// keep Vanilla's stone.
        pub materials: bool = true;
        /// Highlight caverns: great halls, chasms, crystal caverns; 2–4 per km².
        pub highlight: TierOptions = TierOptions {
            enabled: true,
            cell_blocks: 512,
            fill: 0.8,
            variation: 1.0,
            region_cells: 6.0,
            cluster: 0.15,
            cluster_reach_blocks: 250,
        };
        /// Legendary caverns: the underground sea, the abyss, the hollow mountain, the crystal
        /// heart and the frozen cathedral; about one per 36 km². The root cathedral lies under
        /// the world trees instead.
        pub legendary: TierOptions = TierOptions {
            enabled: true,
            cell_blocks: 6144,
            fill: 0.9,
            variation: 0.5,
            region_cells: 3.0,
            cluster: 0.0,
            cluster_reach_blocks: 1024,
        };
        /// Great halls (natural, highlight): ragged halls with columns, bridges and terraces;
        /// size: the width.
        pub great_halls: KindOptions = built(60, 160, 3.0);
        /// Chasms (natural, highlight): ragged rifts crossed by natural bridges; size: the
        /// length.
        pub chasms: KindOptions = built(150, 500, 2.0);
        /// Mountain halls (natural, highlight): halls inside high mountains with windows to
        /// the outside; size: the width.
        pub mountain_halls: KindOptions = built(50, 120, 2.0);
        /// Underground lakes (natural, highlight): still lakes on cavern floors; size: the
        /// width.
        pub underground_lakes: KindOptions = built(20, 80, 1.5);
        /// Lava lakes (natural, highlight): halls deep down whose floor holds a lava lake
        /// with basalt and blackstone shores; size: the width of the hall.
        pub lava_lakes: KindOptions = built(30, 100, 1.0);
        /// Glow caverns (fantasy, highlight): halls with a starry ceiling of glow lichen,
        /// curtains of glow berries and moss floors; their light keeps mobs away; size: the
        /// width.
        pub glow_caverns: KindOptions = built(40, 100, 1.0);
        /// Crystal caverns (fantasy, highlight): halls lined with amethyst, calcite and smooth
        /// basalt, giant amethyst spires leaning out of floors and ceilings (no budding
        /// amethyst); size: the width.
        pub crystal_caverns: KindOptions = built(30, 80, 1.0);
        /// Giant mushroom caverns (fantasy, highlight): halls of giant mushrooms; size: the
        /// width.
        pub mushroom_caverns: KindOptions = built(50, 120, 1.5);
        /// Dripstone cathedrals (natural, highlight): dripstone caves with giant columns;
        /// size: the width.
        pub dripstone_cathedrals: KindOptions = built(40, 100, 2.0);
        /// Shafts (natural, highlight): vertical pits linking cave levels, light shafts from the
        /// surface; size: the depth.
        pub shafts: KindOptions = built(20, 60, 0.5);
        /// Karst galleries (natural, highlight): stacked levels of galleries in karst; size:
        /// the width.
        pub karst_galleries: KindOptions = built(200, 440, 2.0);
        /// Walk-in cave mouths (natural, highlight): big entrances in hillsides and cliffs;
        /// size: the width of the mouth.
        pub walk_in_mouths: KindOptions = built(8, 30, 0.6);
        /// Sinkholes (natural, highlight): collapsed funnels into an upper cave; size: the
        /// width.
        pub sinkholes: KindOptions = built(30, 70, 0.5);
        /// Sea caves (natural, highlight): caves in coastal cliffs at sea level; size: the
        /// length.
        pub sea_caves: KindOptions = built(30, 80, 1.0);
        /// The underground sea (natural, legendary): a vast cavern of columns over a lake with
        /// an island, falls from its roof and, with fantasy on, a glowing ceiling; size: the
        /// width.
        pub underground_sea: KindOptions = built(300, 600, 1.5);
        /// The abyss (natural, legendary): a ragged shaft from a sinkhole down to a lava lake
        /// near the dimension's floor, a ledge spiralling down its walls, bridges across it and
        /// side caves at every level; size: the width of the shaft.
        pub abyss: KindOptions = built(40, 100, 1.5);
        /// The hollow mountain (natural, legendary): a mountain hollowed into one cathedral with
        /// windows in its flanks and terraces down its floor; size: the width.
        pub hollow_mountain: KindOptions = built(120, 250, 2.0);
        /// The crystal heart (fantasy, legendary): a giant geode cavern in shells of smooth
        /// basalt, calcite and amethyst with giant crystals (no budding amethyst); size: the
        /// width.
        pub crystal_heart: KindOptions = built(80, 120, 1.5);
        /// The root cathedral (fantasy, legendary): a lush cavern right under every world tree,
        /// hung with its roots, cave vines with glow berries and azaleas; size: the width.
        pub root_cathedral: KindOptions = built(60, 120, 1.0);
        /// The frozen cathedral (natural, legendary): an ice cavern of ice columns, frozen falls
        /// and a blue ice floor in frozen provinces; size: the width.
        pub frozen_cathedral: KindOptions = built(80, 160, 1.5);
        /// Magma chambers (natural, highlight): closed halls deep in volcanic provinces, their
        /// floor one lava lake, now and then a lava fall from the ceiling; size: the width.
        pub magma_chambers: KindOptions = built(24, 70, 1.0);
        /// Steam grottos (fantasy, highlight): halls in volcanic provinces whose floor steps
        /// down in calcite sinter with warm pools over magma; size: the width.
        pub steam_grottos: KindOptions = built(30, 60, 0.6);
        /// Underground rivers (natural, highlight): galleries whose water steps down in small
        /// falls, banks to walk on; in karst now and then from a ponor to a resurgence; size:
        /// the length.
        pub underground_rivers: KindOptions = built(200, 800, 1.5);
        /// Pocket dressing: the small sights of every cave.
        pub dressing: DressingOptions = DressingOptions::default();
    }
}

impl CavesConfig {
    /// Every built-in kind with its options.
    pub fn kinds(&self) -> impl Iterator<Item = (&'static dyn CaveKind, &KindOptions)> + '_ {
        kinds::REGISTRY.iter().map(|e| (e.kind, (e.options)(self)))
    }

    /// The depth layers of a dimension from `min_y` with its sea at `sea_level`.
    pub fn depths(&self, min_y: i32, sea_level: i32) -> Depths {
        Depths {
            min_y,
            sea_level,
            abyss_blocks: self.layers.abyss_blocks,
            deep_blocks: self.layers.deep_blocks,
            mouth_blocks: self.layers.mouth_blocks,
        }
    }
}

impl Section for CavesConfig {
    const NAME: &'static str = "caves";

    fn rules(&self, problems: &mut Problems) {
        for (name, tier) in [
            ("highlight", &self.highlight),
            ("legendary", &self.legendary),
        ] {
            if tier.cluster_reach_blocks >= tier.cell_blocks {
                problems.push(
                    &format!("{}.{name}.cluster_reach_blocks", Self::NAME),
                    "must be below cell_blocks",
                );
            }
        }
        self.provinces
            .rules(&format!("{}.provinces", Self::NAME), problems);
        for (kind, options) in self.kinds() {
            let at = format!("{}.{}", Self::NAME, kind.name());
            if options.min_size > options.max_size {
                problems.push(
                    &at,
                    format_args!(
                        "min_size {} is above max_size {}",
                        options.min_size, options.max_size
                    ),
                );
            }
            let (low, high) = kind.sizes();
            if options.min_size < low || options.max_size > high {
                problems.push(
                    &at,
                    format_args!(
                        "sizes must lie in {low}..={high} blocks for {}",
                        kind.name()
                    ),
                );
            }
        }
    }
}

/// A cavern of the plan with its shape.
#[derive(Debug, Clone)]
pub struct Sited {
    /// Where, what and how big.
    pub cavern: Cavern,
    /// Its shape, built once with the world model.
    pub shape: Arc<dyn CavernShape>,
}

impl Sited {
    /// Whether its shape's box reaches into the columns `x0..=x1` by `z0..=z1`.
    pub fn reaches(&self, [x0, z0, x1, z1]: [i32; 4]) -> bool {
        let [bx0, _, bz0, bx1, _, bz1] = self.shape.bounds();
        bx0 <= x1 && bx1 >= x0 && bz0 <= z1 && bz1 >= z0
    }
}

/// One enabled kind of a world.
#[derive(Debug, Clone, Copy)]
struct Member {
    /// Its index in the registry: [`Cavern::kind`].
    index: u16,
    kind: &'static dyn CaveKind,
    /// The factor on its weight: frequency, fantasy and intensity.
    factor: f64,
    sizes: (i32, i32),
}

/// The caverns of one tier: the grid and the kinds lying in its cells.
#[derive(Debug)]
struct TierSet {
    tier: CaveTier,
    grid: WonderGrid,
    /// Indices of its kinds in [`CavePlan::members`].
    members: Vec<usize>,
    spots: u64,
    /// How far a candidate moves at most to find room, in blocks: half a cell.
    shift: i32,
    /// How far a cavern's shape may reach from its cell's candidate.
    reach: i32,
    /// How far a candidate may stand outside its cell: a cluster's companions.
    spill: i32,
    cache: Cache<(i32, i32), [Option<Sited>; 3]>,
}

/// The cave plan of a world: a pure function of the seed, the configuration and the model,
/// which every query passes in.
#[derive(Debug)]
pub struct CavePlan {
    members: Vec<Member>,
    tiers: Vec<TierSet>,
    provinces: Option<Provinces>,
    underground: Underground,
    depths: Depths,
    spawn_clearance: i32,
    structure_clearance: i32,
    /// The caverns sited under surface wonders rather than in the grid's cells.
    anchored: Option<Anchored>,
}

/// The root cathedrals under the world trees.
#[derive(Debug)]
struct Anchored {
    /// Where the wonders stand.
    siting: Arc<Siting>,
    /// The wonder kind of the world tree.
    tree: u16,
    /// The root cathedral's index in [`CavePlan::members`].
    member: usize,
    /// How far a cathedral's shape reaches from its tree.
    reach: i32,
    /// The cathedral of each tree asked for lately, by its column.
    cache: Cache<(i32, i32), Option<Sited>>,
}

impl CavePlan {
    /// The plan of `config` with the fantasy dial `fantasy` in a dimension of `depths`, drawn
    /// from `seed`.
    pub fn new(
        config: &CavesConfig,
        fantasy: &FantasyConfig,
        seed: WorldSeed,
        depths: Depths,
    ) -> Self {
        let members: Vec<Member> = if config.enabled {
            kinds::REGISTRY
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let options = (e.options)(config);
                    let fantasy = if e.kind.fantasy() {
                        fantasy.factor()
                    } else {
                        1.0
                    };
                    let factor = options.frequency * fantasy * config.intensity;
                    (options.enabled && factor > 0.0).then(|| Member {
                        index: u16::try_from(i).unwrap_or(u16::MAX),
                        kind: e.kind,
                        factor,
                        sizes: (options.min_size, options.max_size),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let tiers = [
            (CaveTier::Highlight, &config.highlight, "caves.highlight"),
            (CaveTier::Legendary, &config.legendary, "caves.legendary"),
        ]
        .into_iter()
        .filter_map(|(tier, options, name)| {
            let grid = options.grid(seed.derive(name))?;
            let mine: Vec<usize> = (0..members.len())
                .filter(|&m| members[m].kind.tier() == tier)
                .collect();
            if mine.is_empty() {
                return None;
            }
            let reach = mine
                .iter()
                .map(|&m| members[m].kind.extent(members[m].sizes.1).0 + members[m].kind.reach())
                .max()
                .unwrap_or(0);
            let t = grid.tier();
            let spill = if t.cluster > 0.0 { t.cluster_reach } else { 0 };
            let shift = t.cell / 2;
            Some(TierSet {
                tier,
                grid,
                members: mine,
                spots: match tier {
                    CaveTier::Highlight => SPOTS,
                    CaveTier::Legendary => LEGENDARY_SPOTS,
                },
                shift,
                reach: reach + spill + shift,
                spill,
                cache: Cache::new(match tier {
                    CaveTier::Highlight => HIGHLIGHT_CACHE,
                    CaveTier::Legendary => LEGENDARY_CACHE,
                }),
            })
        })
        .collect();
        Self {
            members,
            tiers,
            provinces: config
                .enabled
                .then(|| Provinces::new(&config.provinces, seed.derive("caves.provinces"))),
            underground: Underground::new(seed, depths.sea_level),
            depths,
            spawn_clearance: config.spawn_clearance_blocks,
            structure_clearance: config.structure_clearance_blocks,
            anchored: None,
        }
    }

    /// The plan with root cathedrals under the world trees of `siting`, if both are enabled.
    #[must_use]
    pub fn with_world_trees(mut self, siting: Arc<Siting>) -> Self {
        let member = Self::kind_index("root_cathedral")
            .and_then(|k| self.members.iter().position(|m| m.index == k));
        if let (Some(member), Some(tree)) = (member, siting.enabled("world_tree")) {
            let m = &self.members[member];
            self.anchored = Some(Anchored {
                siting,
                tree,
                member,
                reach: m.kind.extent(m.sizes.1).0 + m.kind.reach(),
                cache: Cache::new(ANCHORED_CACHE),
            });
        }
        self
    }

    /// Whether any cavern can lie in this world.
    pub fn any(&self) -> bool {
        !self.tiers.is_empty() || self.anchored.is_some()
    }

    /// Whether caverns of the kind with index `kind` ([`Self::kind_index`]) can lie in this
    /// world.
    pub fn has_kind(&self, kind: u16) -> bool {
        self.members.iter().any(|m| m.index == kind)
    }

    /// The depth layers of its dimension.
    pub fn depths(&self) -> &Depths {
        &self.depths
    }

    /// The kind of [`Cavern::kind`] `index`.
    pub fn kind(index: u16) -> Option<&'static dyn CaveKind> {
        kinds::REGISTRY.get(usize::from(index)).map(|e| e.kind)
    }

    /// The [`Cavern::kind`] of the kind named `name` (`great_halls`), if there is one.
    pub fn kind_index(name: &str) -> Option<u16> {
        let i = kinds::REGISTRY.iter().position(|e| e.kind.name() == name)?;
        u16::try_from(i).ok()
    }

    /// The provinces at `(x, z)`, blended over their borders; Vanilla's mix (strength 0)
    /// where caves are not planned.
    pub fn province(&self, model: &dyn WorldModel, x: i32, z: i32) -> ProvinceMix {
        self.provinces.as_ref().map_or(
            ProvinceMix {
                weights: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                strength: 0.0,
            },
            |p| p.mix(model, x, z),
        )
    }

    /// Adds every cavern whose shape reaches into the columns `x0..=x1` by `z0..=z1` to `out`,
    /// highlights first, by their cells' order.
    pub fn caves_in(&self, model: &dyn WorldModel, area: [i32; 4], out: &mut Vec<Sited>) {
        self.each(model, area, |s| out.push(s.clone()));
    }

    /// Adds the shapes of the caverns reaching into `area` to `out` ([`Self::caves_in`]).
    pub fn shapes_in(
        &self,
        model: &dyn WorldModel,
        area: [i32; 4],
        out: &mut Vec<Arc<dyn CavernShape>>,
    ) {
        self.each(model, area, |s| out.push(Arc::clone(&s.shape)));
    }

    /// The grid candidates of every tier within the columns `x0..=x1` by `z0..=z1`, whether a
    /// cavern lies there or not: for maps.
    pub fn candidates(&self, area: [i32; 4], out: &mut Vec<(CaveTier, Candidate)>) {
        let mut found = Vec::new();
        for tier in &self.tiers {
            found.clear();
            tier.grid.query(area, 0, &mut found);
            out.extend(found.iter().map(|c| (tier.tier, *c)));
        }
    }

    /// Whether the spawn may lie at `(x, z)`: no cavern within the spawn clearance.
    pub fn spawn(&self, model: &dyn WorldModel, x: i32, z: i32) -> bool {
        let r = self.spawn_clearance;
        let mut clear = true;
        self.each(model, [x - r, z - r, x + r, z + r], |_| clear = false);
        clear
    }

    /// Calls `f` with every cavern reaching into `area`. Cells none of whose candidates can
    /// reach it are not sited: siting reads the model hundreds of times.
    fn each(&self, model: &dyn WorldModel, area: [i32; 4], mut f: impl FnMut(&Sited)) {
        let [x0, z0, x1, z1] = area;
        let mut candidates = Vec::with_capacity(3);
        for tier in &self.tiers {
            let cell = tier.grid.tier().cell;
            let cells = |a: i32, b: i32| {
                a.saturating_sub(tier.reach).div_euclid(cell)
                    ..=b.saturating_add(tier.reach).div_euclid(cell)
            };
            // From a candidate itself, companions outside their cell need no allowance.
            let reach = tier.reach - tier.spill;
            let xs = cells(x0, x1);
            for cz in cells(z0, z1) {
                for cx in xs.clone() {
                    candidates.clear();
                    tier.grid.cell(cx, cz, &mut candidates);
                    if !candidates.iter().any(|c| {
                        c.x.saturating_add(reach) >= x0
                            && c.x.saturating_sub(reach) <= x1
                            && c.z.saturating_add(reach) >= z0
                            && c.z.saturating_sub(reach) <= z1
                    }) {
                        continue;
                    }
                    for s in self.cell(model, tier, cx, cz).iter().flatten() {
                        if s.reaches(area) {
                            f(s);
                        }
                    }
                }
            }
        }
        if let Some(a) = &self.anchored {
            let r = a.reach;
            let mut trees = Vec::new();
            a.siting
                .around(model, [x0 - r, z0 - r, x1 + r, z1 + r], &mut trees);
            for w in trees.iter().filter(|w| w.kind == a.tree) {
                let s = a
                    .cache
                    .get_or_compute((w.x, w.z), || self.anchor(model, a, w));
                if let Some(s) = s.as_ref()
                    && s.reaches(area)
                {
                    f(s);
                }
            }
        }
    }

    /// The root cathedral under the world tree `w`, if it finds room there: where its first
    /// draw meets an underground structure, smaller and lower ones nearer the roots try again.
    fn anchor(&self, model: &dyn WorldModel, a: &Anchored, w: &Wonder) -> Option<Sited> {
        let member = &self.members[a.member];
        let first = mix64(w.seed ^ ANCHOR ^ u64::from(member.index));
        let character = self.province(model, w.x, w.z).dominant();
        (0..ANCHOR_TRIES).find_map(|k| {
            let seed = if k == 0 {
                first
            } else {
                mix64(first ^ u64::from(k))
            };
            let shrink = 1.0 - 0.3 * f64::from(k);
            let size = draw_size(member.sizes, hash::unit(mix64(seed ^ SIZE)) * shrink);
            let (radius, half_height) = member.kind.extent(size);
            let cavern = Cavern {
                kind: member.index,
                tier: member.kind.tier(),
                x: w.x,
                y: self.depths.sea_level,
                z: w.z,
                size,
                radius,
                half_height,
                angle: crate::to_f32(hash::unit(mix64(seed ^ ANGLE)) * std::f64::consts::TAU),
                layer: CaveLayer::Upper,
                character,
                seed,
            };
            self.place(model, member, cavern)
        })
    }

    /// The caverns of cell `(cx, cz)` of `tier`.
    fn cell(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        cx: i32,
        cz: i32,
    ) -> Arc<[Option<Sited>; 3]> {
        tier.cache
            .get_or_compute((cx, cz), || self.site_cell(model, tier, cx, cz))
    }

    /// Sites the candidates of cell `(cx, cz)`: none of a kind its neighbours of a lower
    /// parity class or its cell's earlier candidates already have.
    fn site_cell(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        cx: i32,
        cz: i32,
    ) -> [Option<Sited>; 3] {
        let mut out = [None, None, None];
        let mut candidates = Vec::with_capacity(3);
        tier.grid.cell(cx, cz, &mut candidates);
        let mut own = Vec::new();
        let mut neighbours = None;
        for c in &candidates {
            let Some(slot) = out.get_mut(usize::from(c.member)) else {
                continue;
            };
            *slot = match tier.tier {
                CaveTier::Highlight => self.site(model, tier, c, &own, &mut neighbours),
                CaveTier::Legendary => self.site_legendary(model, tier, c, &own),
            };
            if let Some(s) = slot {
                own.push(s.cavern.kind);
            }
        }
        out
    }

    /// The kinds of the caverns of the neighbours of cell `(cx, cz)` of a lower parity class.
    fn neighbour_kinds(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        cell: (i32, i32),
    ) -> Vec<u16> {
        self.neighbour_sites(model, tier, cell)
            .into_iter()
            .map(|(kind, _, _)| kind)
            .collect()
    }

    /// The kinds and columns of the caverns of the neighbours of cell `(cx, cz)` of a lower
    /// parity class.
    fn neighbour_sites(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        (cx, cz): (i32, i32),
    ) -> Vec<(u16, i32, i32)> {
        let class = parity(cx, cz);
        let mut sites = Vec::new();
        for (dx, dz) in NEIGHBOURS {
            let (nx, nz) = (cx + dx, cz + dz);
            if parity(nx, nz) < class {
                sites.extend(
                    self.cell(model, tier, nx, nz)
                        .iter()
                        .flatten()
                        .map(|s| (s.cavern.kind, s.cavern.x, s.cavern.z)),
                );
            }
        }
        sites
    }

    /// Spot `spot` of candidate `c`: its own column first, then others within half a cell.
    fn spot(tier: &TierSet, c: &Candidate, spot: u64) -> (i32, i32) {
        if spot == 0 {
            return (c.x, c.z);
        }
        let draw = |salt: u64| 2.0 * hash::unit(mix64(c.seed ^ SPOT ^ salt)) - 1.0;
        let shift = f64::from(tier.shift);
        (
            offset(c.x, draw(spot) * shift),
            offset(c.z, draw(spot << 8) * shift),
        )
    }

    /// The legendary cavern of candidate `c`: nearly every cell holds one. Its spots on dry land
    /// (a legendary cavern is reached on foot) first try a few kinds drawn by how well they fit
    /// there; where none finds room, every other kind its province allows tries in a fresh draw.
    /// None of `own`, and none within [`LEGENDARY_APART`] of a neighbour's cavern of its kind.
    fn site_legendary(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        c: &Candidate,
        own: &[u16],
    ) -> Option<Sited> {
        let near = self.neighbour_sites(model, tier, c.cell);
        let mut spots = Vec::new();
        for spot in 0..tier.spots {
            let (x, z) = Self::spot(tier, c, spot);
            let mut sample = [ColumnSample::default()];
            model.sample(&[[x, z]], GROUND, &mut sample);
            let [ground] = sample;
            if ground.water_level > ground.height
                || ground.height <= crate::as_f32(self.depths.sea_level)
            {
                continue;
            }
            model.sample(&[[x, z]], CLIMATE, &mut sample);
            let [column] = sample;
            let landform = model.landform_name(column.landform);
            let mix = self.province(model, x, z);
            let chances: Vec<f64> = tier
                .members
                .iter()
                .map(|&m| {
                    let member = &self.members[m];
                    if own.contains(&member.index) {
                        return 0.0;
                    }
                    member.kind.weight(&mix, &column, landform).clamp(0.0, 1.0) * member.factor
                })
                .collect();
            spots.push((spot, (x, z), mix.dominant(), chances));
        }
        let try_member = |i: usize, (x, z): (i32, i32), character: Character| {
            let member = &self.members[tier.members[i]];
            let crowded = near.iter().any(|&(kind, nx, nz)| {
                kind == member.index && f64::from(nx - x).hypot(f64::from(nz - z)) < LEGENDARY_APART
            });
            if crowded {
                return None;
            }
            self.fit(model, member, c, (x, z), character)
        };
        // The kinds as they fit, a few per spot.
        let mut left = Vec::with_capacity(spots.len());
        for (spot, at, character, chances) in &spots {
            let mut chances = chances.clone();
            for attempt in 0..TRIES {
                let Some(i) = pick(
                    &chances,
                    hash::unit(mix64(c.seed ^ PICK ^ (spot * TRIES + attempt))),
                ) else {
                    break;
                };
                chances[i] = 0.0;
                if let Some(sited) = try_member(i, *at, *character) {
                    return Some(sited);
                }
            }
            left.push((*spot, *at, *character, chances));
        }
        // The fallback: every kind left that the province allows.
        for (spot, at, character, mut chances) in left {
            let mut draw = 0;
            while let Some(i) = pick(
                &chances,
                hash::unit(mix64(c.seed ^ FALLBACK ^ (spot << 8 | draw))),
            ) {
                draw += 1;
                chances[i] = 0.0;
                if let Some(sited) = try_member(i, at, character) {
                    return Some(sited);
                }
            }
        }
        None
    }

    /// The cavern at candidate `c`, if one fits: a kind drawn by how well each fits, none of
    /// `own` or the neighbours'. Where its first choices find no room, the candidate tries a
    /// few spots nearby.
    fn site(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        c: &Candidate,
        own: &[u16],
        neighbours: &mut Option<Vec<u16>>,
    ) -> Option<Sited> {
        for spot in 0..tier.spots {
            let (x, z) = Self::spot(tier, c, spot);
            let mut sample = [ColumnSample::default()];
            model.sample(&[[x, z]], CLIMATE, &mut sample);
            let [column] = sample;
            let landform = model.landform_name(column.landform);
            let mix = self.province(model, x, z);
            let mut chances: Vec<f64> = tier
                .members
                .iter()
                .map(|&m| {
                    let member = &self.members[m];
                    member.kind.weight(&mix, &column, landform).clamp(0.0, 1.0) * member.factor
                })
                .collect();
            // The candidate's own spot decides whether a cavern lies here at all: where little
            // fits, the cell stays quiet.
            if spot == 0 {
                let total: f64 = chances.iter().sum();
                if hash::unit(mix64(c.seed ^ ACCEPT)) >= total.min(1.0) {
                    return None;
                }
            }
            for attempt in 0..TRIES {
                let Some(i) = pick(
                    &chances,
                    hash::unit(mix64(c.seed ^ PICK ^ (spot * TRIES + attempt))),
                ) else {
                    break;
                };
                chances[i] = 0.0;
                let member = &self.members[tier.members[i]];
                if own.contains(&member.index) {
                    continue;
                }
                let Some(sited) = self.fit(model, member, c, (x, z), mix.dominant()) else {
                    continue;
                };
                let taken =
                    neighbours.get_or_insert_with(|| self.neighbour_kinds(model, tier, c.cell));
                if !taken.contains(&member.index) {
                    return Some(sited);
                }
            }
        }
        None
    }

    /// The cavern of `member` for candidate `c` at `(x, z)` in a province of `character`, if
    /// it finds room there.
    fn fit(
        &self,
        model: &dyn WorldModel,
        member: &Member,
        c: &Candidate,
        (x, z): (i32, i32),
        character: Character,
    ) -> Option<Sited> {
        let size = draw_size(member.sizes, c.size);
        let (radius, half_height) = member.kind.extent(size);
        let seed = mix64(c.seed ^ u64::from(member.index));
        let layers = member.kind.layers();
        let count = u64::try_from(layers.len()).unwrap_or(1).max(1);
        let layer = *layers.get(usize::try_from(mix64(seed ^ LAYER) % count).ok()?)?;
        let (bottom, top) = self.depths.range(layer, self.depths.sea_level);
        let bottom = bottom.max(self.depths.min_y + FLOOR_BLOCKS + half_height);
        if top < bottom {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a share of a layer's blocks"
        )]
        let y = bottom + (hash::unit(mix64(seed ^ DEPTH)) * f64::from(top - bottom + 1)) as i32;
        let cavern = Cavern {
            kind: member.index,
            tier: member.kind.tier(),
            x,
            y: y.min(top),
            z,
            size,
            radius,
            half_height,
            angle: crate::to_f32(hash::unit(mix64(seed ^ ANGLE)) * std::f64::consts::TAU),
            layer,
            character,
            seed,
        };
        self.place(model, member, cavern)
    }

    /// `cavern` with the shape of `member`, if it finds room there and keeps clear of the
    /// underground structures.
    fn place(&self, model: &dyn WorldModel, member: &Member, cavern: Cavern) -> Option<Sited> {
        let shape = member.kind.build(&cavern, model)?;
        let mut boxes = Vec::new();
        shape.boxes(&mut boxes);
        boxes
            .iter()
            .all(|b| self.underground.clear(model, *b, self.structure_clearance))
            .then_some(Sited { cavern, shape })
    }
}

/// The cave plan of a world on its model, for the steps and tools that ask without one in
/// hand.
#[derive(Debug)]
pub struct Caves {
    plan: Arc<CavePlan>,
    model: Arc<dyn WorldModel>,
}

impl Caves {
    /// The plan `plan` on `model`.
    pub fn on(plan: Arc<CavePlan>, model: Arc<dyn WorldModel>) -> Self {
        Self { plan, model }
    }

    /// The plan.
    pub fn plan(&self) -> &Arc<CavePlan> {
        &self.plan
    }

    /// The caverns reaching into the columns `area` ([`CavePlan::caves_in`]).
    pub fn caves_in(&self, area: [i32; 4], out: &mut Vec<Sited>) {
        self.plan.caves_in(&*self.model, area, out);
    }

    /// The shapes of the caverns reaching into the columns `area` ([`CavePlan::shapes_in`]).
    pub fn shapes_in(&self, area: [i32; 4], out: &mut Vec<Arc<dyn CavernShape>>) {
        self.plan.shapes_in(&*self.model, area, out);
    }

    /// The provinces at `(x, z)` ([`CavePlan::province`]).
    pub fn province(&self, x: i32, z: i32) -> ProvinceMix {
        self.plan.province(&*self.model, x, z)
    }

    /// Whether the spawn may lie at `(x, z)` ([`CavePlan::spawn`]).
    pub fn spawn(&self, x: i32, z: i32) -> bool {
        self.plan.spawn(&*self.model, x, z)
    }
}

/// A size in `sizes` (inclusive) at the share `share` (`0..1`) of their range.
fn draw_size((low, high): (i32, i32), share: f64) -> i32 {
    let span = f64::from(high - low);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a share of a size range in i32"
    )]
    let off = ((span + 1.0) * share).floor().min(span) as i32;
    low + off
}

/// `v` moved by `by` blocks (at most a cell).
fn offset(v: i32, by: f64) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "at most a cell, an i32")]
    let by = by.round() as i32;
    v.saturating_add(by)
}

/// The parity class of cell `(cx, cz)`: neighbouring cells never share one.
const fn parity(cx: i32, cz: i32) -> i32 {
    (cx & 1) + 2 * (cz & 1)
}

#[cfg(test)]
mod tests;
