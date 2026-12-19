//! Wonders: the sited highlights of the landscape (`docs/design/fantasy-nature.md`, sections 2,
//! 5 and 6).
//!
//! Where a wonder may stand comes from a [`WonderGrid`] per tier: highlights (floating islands,
//! volcanoes, giant arches) about once per square kilometre, legendary wonders (a floating
//! archipelago, a world tree) about once per 64 km². Each tier's grid is configured in
//! `[wonders.<tier>]`: its mean spacing, how many cells hold one, how much richer and quieter
//! regions differ and how often wonders come in clusters.
//!
//! Which wonder stands at a candidate, and how big, is drawn from the kinds that fit there
//! ([`WonderKind`], registered in [`kinds`]): by the climate and landform of its centre, each
//! kind's frequency and, for fantasy kinds, the fantasy intensity. Size and kind are random per
//! candidate. A kind stands only on its ground (dry land, a shallow coast, a lake), keeps
//! `structure_clearance_blocks` from every building ground of a structure ([`Field::Site`]) and
//! never stands next to one of its own kind in a neighbouring cell: of two neighbouring cells,
//! the one of the lower parity class (`cx & 1 + 2 (cz & 1)`) chooses first, so the choice is a
//! pure function of the seed and the model whichever area asks first. The spawn keeps
//! `spawn_clearance_blocks` from every wonder and prefers one in view ([`Wonders::spawn`]).
//!
//! Every later step asks [`Wonders::around`] for the wonders reaching into its area; trees and
//! natural features keep off their footprints ([`Clearings`]).

mod blocks;
mod kinds;
mod sculpts;
mod shaped;

use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{Bounds, WaterBodies, WonderGround, WonderKind, WonderTier};
use soulgen_core::seed::WorldSeed;
use soulgen_core::tree::{Clearings, Disc};
use soulgen_core::wonder_grid::{Candidate, Tier, WonderGrid};
use soulgen_noise::hash::{self, mix64};

use crate::fantasy::FantasyConfig;
use kinds::{Member, members};

pub(crate) use blocks::ShapedBlocks;
pub use sculpts::OverhangOptions;
pub(crate) use sculpts::{FallCaves, IslandFalls, sculpts};
pub use shaped::{
    Cenote, Form, NEARBY, Nearby, SeaKarst, Shape, ShapedWonders, Volcano, VolcanoColumn,
};

/// Kinds a candidate tries per spot: its first choice may find no room there or stand next to
/// one of its kind.
const TRIES: u64 = 3;
/// Spots a highlight candidate tries: its own and others within [`TierSet::shift`] of it.
const SPOTS: u64 = 5;
/// Spots a legendary candidate tries: its large footprint needs a wide stretch free of
/// structure sites.
const LEGENDARY_SPOTS: u64 = 16;
/// How far a lake wonder looks for its lake, in blocks.
const LAKE_REACH: i32 = 256;
/// Blocks between the points a footprint is searched for structure sites at: below the
/// narrowest building ground.
const SITE_SPACING: i32 = 24;
/// Of the 16 points around a land wonder, how many must be dry.
const DRY_AROUND: usize = 12;
/// Deepest water at the centre of a coast wonder: shallow seas only, so ocean monuments in
/// deep ocean are never touched.
const COAST_DEPTH: f32 = 20.0;
/// Deepest water anywhere around a coast wonder.
const COAST_DEEPEST: f32 = 30.0;
/// How far beyond the spawn clearance a wonder still shows from the spawn, in blocks.
const SHOWCASE_BLOCKS: i32 = 250;
/// Penalty points of a spawn with no wonder in view (one point is worth 512 blocks of
/// distance from 0, 0 in the spawn search).
const NO_SHOWCASE_PENALTY: f64 = 0.5;
/// Cells of the highlight tier kept: those around a few generation fronts. Each entry holds
/// three `Option<Wonder>` (about 130 bytes) besides the cache's own 64.
const HIGHLIGHT_CACHE: usize = 256;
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
/// The fields a kind's weight needs: climate and landform, no hydrology.
const CLIMATE: FieldSet = FieldSet::of(&[
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Landform,
]);
/// Salts of a candidate's draws.
const ACCEPT: u64 = 0xacce;
const PICK: u64 = 0x91c4;
const SPOT: u64 = 0x5907;

soulgen_config::options! {
    /// One tier of wonders: how far apart and how evenly they stand.
    pub struct TierOptions {
        /// Whether wonders of this tier stand at all.
        pub enabled: bool = true;
        /// Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
        /// holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
        /// almost two cells apart.
        pub cell_blocks: i32 = 1024, 64..=65536;
        /// Share of cells holding a wonder in a region of average richness.
        pub fill: f64 = 0.8, 0.0..=1.0;
        /// How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
        /// stretches to regions with a wonder in every cell.
        pub variation: f64 = 1.0, 0.0..=1.0;
        /// Size of the richer and quieter regions, in cells.
        pub region_cells: f64 = 5.0, 1.0..=64.0;
        /// Share of wonders that bring one or two more close by (a cluster of 2 or 3).
        pub cluster: f64 = 0.12, 0.0..=1.0;
        /// The farthest a wonder of a cluster stands from the first one, in blocks; below
        /// `cell_blocks`.
        pub cluster_reach_blocks: i32 = 300, 16..=16384;
    }
}

impl TierOptions {
    /// The grid of the tier, drawn from `seed`; `None` if switched off.
    pub fn grid(&self, seed: u64) -> Option<WonderGrid> {
        self.enabled.then(|| {
            WonderGrid::new(
                seed,
                Tier {
                    cell: self.cell_blocks,
                    fill: self.fill,
                    variation: self.variation,
                    region: self.region_cells,
                    cluster: self.cluster,
                    cluster_reach: self.cluster_reach_blocks,
                },
            )
        })
    }
}

soulgen_config::options! {
    /// One kind of wonder: whether, how often and how big.
    pub struct KindOptions {
        /// Whether the kind stands at all.
        pub enabled: bool = false;
        /// How often it stands where it fits, relative to the other kinds of its tier: 2 twice
        /// as often as 1.
        pub frequency: f64 = 1.0, 0.0..=10.0;
        /// Smallest size, in blocks (what is measured depends on the kind).
        pub min_size: i32 = 40, 1..=4096;
        /// Largest size, in blocks.
        pub max_size: i32 = 80, 1..=4096;
    }
}

/// A kind's options, off until its shape is built.
const fn kind(min_size: i32, max_size: i32) -> KindOptions {
    KindOptions {
        enabled: false,
        frequency: 1.0,
        min_size,
        max_size,
    }
}

/// A kind's options whose shape is built: on.
const fn built(min_size: i32, max_size: i32) -> KindOptions {
    KindOptions {
        enabled: true,
        ..kind(min_size, max_size)
    }
}

soulgen_config::options! {
    /// Wonders: the sited highlights of the landscape, their tiers and their kinds. Kinds whose
    /// shapes are still to come are off; switched on, they already keep their ground clear of
    /// trees and rocks and show on the wonder map.
    pub struct WondersConfig {
        /// Whether wonders stand at all.
        pub enabled: bool = true;
        /// Blocks every wonder's footprint keeps from the spawn; the spawn prefers a place with
        /// a wonder in view just beyond.
        pub spawn_clearance_blocks: i32 = 300, 0..=4096;
        /// Blocks every wonder's footprint keeps from the building ground of every structure
        /// that may start there (villages, outposts, temples, ...).
        pub structure_clearance_blocks: i32 = 40, 0..=512;
        /// Highlights: floating islands, volcanoes, giant arches, crystal fields; about one per
        /// square kilometre.
        pub highlight: TierOptions = TierOptions::default();
        /// Legendary wonders: a floating archipelago, a world tree, a caldera lake; about one
        /// per 64 km².
        pub legendary: TierOptions = TierOptions {
            enabled: true,
            cell_blocks: 8192,
            fill: 0.9,
            variation: 0.5,
            region_cells: 3.0,
            cluster: 0.0,
            cluster_reach_blocks: 1024,
        };
        /// Floating islands (fantasy, highlight): groups of islands with waterfalls above
        /// meadows, plains and forests; size: the spread of the group.
        pub floating_islands: KindOptions = built(60, 160);
        /// Giant arches (fantasy, highlight): rock arches and natural bridges over valleys and
        /// gorges of mesas, canyons, plateaus and mountains; size: the span.
        pub giant_arches: KindOptions = built(30, 90);
        /// Sea stacks (natural, highlight): pillars, sea arches and skerries off rocky coasts,
        /// in shallow water only; size: the spread of the group.
        pub sea_stacks: KindOptions = built(40, 120);
        /// Volcanoes (fantasy, highlight): cones with a lava crater in the mountains, never in
        /// village biomes; size: the width of the base.
        pub volcanoes: KindOptions = KindOptions {
            frequency: 1.5,
            ..built(160, 400)
        };
        /// Share of volcanoes whose crater holds a lava lake; the others hold a lake of water.
        /// Lava never flows and keeps 8 blocks from anything that burns.
        pub volcano_lava: f64 = 0.6, 0.0..=1.0;
        /// Cenotes (natural, highlight): open sinkholes with a clear pool in warm, humid karst
        /// and jungle; size: the width of the opening.
        pub cenotes: KindOptions = built(20, 60);
        /// Sea karst (fantasy, highlight): bays full of rock pillars off warm coasts; size: the
        /// spread of the bay.
        pub sea_karst: KindOptions = built(80, 200);
        /// Giant trees (natural, highlight): trees 30–60 blocks high with root caves in
        /// forests; size: the height.
        pub giant_trees: KindOptions = built(30, 60);
        /// Giant mushroom forests (fantasy, highlight): huge glowing mushrooms in dark forests
        /// and swamps; size: the spread of the forest.
        pub mushroom_forests: KindOptions = built(80, 200);
        /// Hoodoo valleys (natural, highlight): stone forests of banded hoodoos in badlands
        /// and deserts; size: the spread of the valley.
        pub hoodoo_valleys: KindOptions = kind(80, 200);
        /// Crystal fields (fantasy, highlight): hollows with amethyst spires on calcite and
        /// tuff, geodes cut open and a crystal grotto in the hillside beside them, in hills and
        /// mountains; size: the width of the hollow.
        pub crystal_fields: KindOptions = built(30, 60);
        /// Glowing lakes (fantasy, highlight): lakes of humid land glowing at night with sea
        /// pickles and glow lichen on their bed and shroomlight in their banks; size: the width
        /// of the glowing part.
        pub glowing_lakes: KindOptions = built(30, 80);
        /// Hot springs (fantasy, highlight): steaming pools with calcite and terracotta rims
        /// and geyser cones in cold mountains and plateaus; size: the spread of the basin.
        pub hot_springs: KindOptions = built(20, 60);
        /// The world tree (fantasy, legendary): one tree of 80 blocks and more; size: the
        /// height.
        pub world_tree: KindOptions = built(80, 120);
        /// A floating archipelago (fantasy, legendary): 20 and more floating islands joined by
        /// bridges of fallen logs; size: the spread.
        pub floating_archipelago: KindOptions = built(300, 600);
        /// A caldera lake (fantasy, legendary): a vast volcano crater with a lake and an
        /// island; size: the width of the caldera.
        pub caldera_lake: KindOptions = kind(400, 700);
        /// A great canyon (natural, legendary): a gorge across hot, dry land with bridges;
        /// size: the length.
        pub great_canyon: KindOptions = kind(600, 1200);
        /// Sinter terraces (fantasy, highlight): white calcite pools stepping down a slope from
        /// a steaming spring in hills, mountains, savannas and badlands; size: the length of
        /// the cascade.
        pub sinter_terraces: KindOptions = built(30, 80);
        /// Steaming vents on the flanks of volcanoes, per 100 blocks of a volcano's width: 0
        /// none.
        pub volcano_vents: f64 = 2.0, 0.0..=10.0;
        /// Dripstone grottos (natural, highlight): a grotto dug into a slope of hills and
        /// mountains, opening at its foot, with dripstone, stalactites and stalagmites; size: how
        /// far it runs into the slope.
        pub dripstone_grottos: KindOptions = built(12, 24);
        /// Overhangs (natural, notable): rock shelves sticking out of the edges of high cliffs
        /// in mountains, canyons, plateaus and coasts.
        pub overhangs: OverhangOptions = OverhangOptions::default();
        /// Waterfall caves (natural, notable): a hollow behind the curtain of every river
        /// waterfall of 12 blocks and more that falls free into its pool.
        pub waterfall_caves: bool = true;
    }
}

impl WondersConfig {
    /// Every tier's options with its name.
    pub fn tiers(&self) -> [(&'static str, &TierOptions); 2] {
        [
            ("highlight", &self.highlight),
            ("legendary", &self.legendary),
        ]
    }

    /// Every built-in kind with its options.
    pub fn kinds(&self) -> impl Iterator<Item = (&'static dyn WonderKind, &KindOptions)> + '_ {
        kinds::REGISTRY.iter().map(|e| (e.kind, (e.options)(self)))
    }
}

impl Section for WondersConfig {
    const NAME: &'static str = "wonders";

    fn rules(&self, problems: &mut Problems) {
        for (name, tier) in self.tiers() {
            if tier.cluster_reach_blocks >= tier.cell_blocks {
                problems.push(
                    &format!("{}.{name}.cluster_reach_blocks", Self::NAME),
                    "must be below cell_blocks",
                );
            }
        }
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

/// One wonder: what, where and how big.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wonder {
    /// Its kind, as an index ([`Wonders::kind`]).
    pub kind: u16,
    /// Block X of its centre.
    pub x: i32,
    /// Block Z of its centre.
    pub z: i32,
    /// Its size in blocks (what is measured depends on the kind).
    pub size: i32,
    /// The radius of its footprint, in blocks.
    pub radius: i32,
    /// Everything else random about it comes from here.
    pub seed: u64,
}

impl Wonder {
    /// Whether its footprint reaches into the blocks `x0..=x1` by `z0..=z1`.
    fn reaches(&self, [x0, z0, x1, z1]: [i32; 4]) -> bool {
        let dx = i64::from((x0 - self.x).max(self.x - x1).max(0));
        let dz = i64::from((z0 - self.z).max(self.z - z1).max(0));
        let r = i64::from(self.radius);
        dx * dx + dz * dz <= r * r
    }

    /// Blocks from `(x, z)` to the edge of its footprint, `0` inside.
    fn distance(&self, x: i32, z: i32) -> f64 {
        let d = f64::from(x - self.x).hypot(f64::from(z - self.z));
        (d - f64::from(self.radius)).max(0.0)
    }
}

/// The wonders of one tier: the grid and the kinds standing in its cells.
#[derive(Debug)]
struct TierSet {
    tier: WonderTier,
    grid: WonderGrid,
    /// Indices of its kinds in [`Wonders::members`].
    members: Vec<usize>,
    /// Spots a candidate tries.
    spots: u64,
    /// How far a candidate moves at most to find room, in blocks along each axis: a quarter of
    /// a cell.
    shift: i32,
    /// How far a wonder may reach from its cell's candidate: its largest footprint, the way to
    /// a lake, the move to find room and the spread of a cluster.
    reach: i32,
    /// The wonders of each cell asked for lately, by their members' order.
    cache: Cache<(i32, i32), [Option<Wonder>; 3]>,
}

/// Where the wonders of a world stand, given its model: a pure function of the seed, the
/// configuration and the model, which every query passes in. The terrain's sculpts ask it with
/// the model they belong to, so it holds none itself.
#[derive(Debug)]
pub struct Siting {
    members: Vec<Member>,
    tiers: Vec<TierSet>,
    spawn_clearance: i32,
    structure_clearance: i32,
    /// The wonders the model shapes into its ground: they take their candidates first.
    shaped: Option<Arc<ShapedWonders>>,
}

impl Siting {
    /// The wonders of `config` with the fantasy dial `fantasy`, drawn from `seed`.
    pub fn new(config: &WondersConfig, fantasy: &FantasyConfig, seed: WorldSeed) -> Self {
        let members = members(config, fantasy);
        let tiers = [
            (
                WonderTier::Highlight,
                &config.highlight,
                "wonders.highlight",
            ),
            (
                WonderTier::Legendary,
                &config.legendary,
                "wonders.legendary",
            ),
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
            let radius = mine
                .iter()
                .map(|&m| members[m].kind.radius(members[m].sizes.1))
                .max()
                .unwrap_or(0);
            let lake = mine
                .iter()
                .any(|&m| members[m].kind.ground() == WonderGround::Lake);
            let t = grid.tier();
            let spill = if t.cluster > 0.0 { t.cluster_reach } else { 0 };
            let shift = t.cell / 4;
            Some(TierSet {
                tier,
                grid,
                members: mine,
                spots: match tier {
                    WonderTier::Highlight => SPOTS,
                    WonderTier::Legendary => LEGENDARY_SPOTS,
                },
                shift,
                reach: radius + spill + shift + if lake { LAKE_REACH } else { 0 },
                cache: Cache::new(match tier {
                    WonderTier::Highlight => HIGHLIGHT_CACHE,
                    WonderTier::Legendary => LEGENDARY_CACHE,
                }),
            })
        })
        .collect();
        Self {
            members,
            tiers,
            spawn_clearance: config.spawn_clearance_blocks,
            structure_clearance: config.structure_clearance_blocks,
            shaped: None,
        }
    }

    /// The siting with the model's shaped wonders ([`crate::model::Model::shaped`]), which
    /// take their candidates of the highlight grid first; without them, their kinds never
    /// stand.
    #[must_use]
    pub fn with_shaped(mut self, shaped: Option<Arc<ShapedWonders>>) -> Self {
        self.shaped = shaped;
        self
    }

    /// Whether any wonder can stand.
    pub fn any(&self) -> bool {
        !self.tiers.is_empty()
    }

    /// The kind of [`Wonder::kind`] `index`.
    pub fn kind(&self, index: u16) -> Option<&'static dyn WonderKind> {
        kinds::REGISTRY.get(usize::from(index)).map(|e| e.kind)
    }

    /// The index of kind `name` if it is enabled ([`Wonder::kind`]).
    pub fn enabled(&self, name: &str) -> Option<u16> {
        self.members
            .iter()
            .find(|m| m.kind.name() == name)
            .map(|m| m.index)
    }

    /// Whether wonders of kind `index` ([`Wonder::kind`]) stand in this world.
    pub fn stands(&self, index: u16) -> bool {
        self.tiers.iter().flat_map(|t| &t.members).any(|&m| {
            self.members
                .get(m)
                .is_some_and(|member| member.index == index)
        })
    }

    /// The [`Wonder::kind`] of the kind named `name` (`giant_trees`), if there is one.
    pub fn kind_index(name: &str) -> Option<u16> {
        let i = kinds::REGISTRY.iter().position(|e| e.kind.name() == name)?;
        u16::try_from(i).ok()
    }

    /// Adds every wonder whose footprint reaches into the blocks `x0..=x1` by `z0..=z1` to
    /// `out`, highlights first, by their cells' order.
    pub fn around(&self, model: &dyn WorldModel, area: [i32; 4], out: &mut Vec<Wonder>) {
        self.each(model, area, |w| out.push(*w));
    }

    /// The grid candidates of every tier within the blocks `x0..=x1` by `z0..=z1`, whether a
    /// wonder stands there or not: for maps.
    pub fn candidates(&self, area: [i32; 4], out: &mut Vec<Candidate>) {
        for tier in &self.tiers {
            tier.grid.query(area, 0, out);
        }
    }

    /// The spawn's view of the wonders at `(x, z)`: `None` when a footprint lies within the
    /// spawn clearance, else the penalty of the place, `0` with a wonder in view just beyond the
    /// clearance.
    pub fn spawn(&self, model: &dyn WorldModel, x: i32, z: i32) -> Option<f64> {
        let view = self.spawn_clearance + SHOWCASE_BLOCKS;
        let (mut blocked, mut showcase) = (false, false);
        self.each(model, [x - view, z - view, x + view, z + view], |w| {
            let d = w.distance(x, z);
            blocked |= d < f64::from(self.spawn_clearance);
            showcase |= d <= f64::from(view);
        });
        (!blocked).then_some(if showcase { 0.0 } else { NO_SHOWCASE_PENALTY })
    }

    /// Calls `f` with every wonder reaching into `area`.
    pub(crate) fn each(&self, model: &dyn WorldModel, area: [i32; 4], mut f: impl FnMut(&Wonder)) {
        let [x0, z0, x1, z1] = area;
        for tier in &self.tiers {
            let cell = tier.grid.tier().cell;
            let cells = |a: i32, b: i32| {
                a.saturating_sub(tier.reach).div_euclid(cell)
                    ..=b.saturating_add(tier.reach).div_euclid(cell)
            };
            let xs = cells(x0, x1);
            for cz in cells(z0, z1) {
                for cx in xs.clone() {
                    for w in self.cell(model, tier, cx, cz).iter().flatten() {
                        if w.reaches(area) {
                            f(w);
                        }
                    }
                }
            }
        }
    }

    /// The wonders of cell `(cx, cz)` of `tier`.
    fn cell(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        cx: i32,
        cz: i32,
    ) -> Arc<[Option<Wonder>; 3]> {
        tier.cache
            .get_or_compute((cx, cz), || self.site_cell(model, tier, cx, cz))
    }

    /// Sites the candidates of cell `(cx, cz)`: none of them of a kind its neighbours of a
    /// lower parity class or its cell's earlier candidates already have.
    fn site_cell(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        cx: i32,
        cz: i32,
    ) -> [Option<Wonder>; 3] {
        let mut out = [None; 3];
        let mut candidates = Vec::with_capacity(3);
        tier.grid.cell(cx, cz, &mut candidates);
        if candidates.is_empty() {
            return out;
        }
        let mut taken = Taken {
            cell: (cx, cz),
            own: Vec::new(),
            neighbours: None,
        };
        let shaped = match (&self.shaped, tier.tier) {
            (Some(shaped), WonderTier::Highlight) => Some(shaped.cell(model, cx, cz)),
            _ => None,
        };
        for c in &candidates {
            let Some(slot) = out.get_mut(usize::from(c.member)) else {
                continue;
            };
            let shape = shaped
                .as_ref()
                .and_then(|s| s.get(usize::from(c.member)).copied().flatten());
            *slot = match shape {
                Some(shape) => Some(shape.wonder()),
                None => self.site(model, tier, c, &mut taken),
            };
            if let Some(w) = slot {
                taken.own.push(w.kind);
            }
        }
        out
    }

    /// The kinds of the wonders of the neighbours of cell `(cx, cz)` of a lower parity class.
    fn neighbour_kinds(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        (cx, cz): (i32, i32),
    ) -> Vec<u16> {
        let class = parity(cx, cz);
        let mut kinds = Vec::new();
        for (dx, dz) in NEIGHBOURS {
            let (nx, nz) = (cx + dx, cz + dz);
            if parity(nx, nz) < class {
                kinds.extend(
                    self.cell(model, tier, nx, nz)
                        .iter()
                        .flatten()
                        .map(|w| w.kind),
                );
            }
        }
        kinds
    }

    /// The wonder at candidate `c`, if one fits: a kind drawn by how well each fits, none of
    /// `taken`. Where its first choices find no room (a structure site, water, a slope of the
    /// wrong ground), the candidate tries a few spots nearby.
    fn site(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        c: &Candidate,
        taken: &mut Taken,
    ) -> Option<Wonder> {
        let sea = crate::as_f32(model.sea_level());
        for spot in 0..tier.spots {
            let (x, z) = if spot == 0 {
                (c.x, c.z)
            } else {
                let draw = |salt: u64| 2.0 * hash::unit(mix64(c.seed ^ SPOT ^ salt)) - 1.0;
                let shift = f64::from(tier.shift);
                (
                    offset(c.x, draw(spot) * shift),
                    offset(c.z, draw(spot << 8) * shift),
                )
            };
            // Climate and landform first: where no kind fits whatever the ground, the
            // hydrology (costly far from where the world was generated yet) is not needed.
            let mut sample = [ColumnSample::default()];
            model.sample(&[[x, z]], CLIMATE, &mut sample);
            let landform = model.landform_name(sample[0].landform);
            let most: f64 = tier
                .members
                .iter()
                .map(|&m| {
                    let member = &self.members[m];
                    member.kind.weight(&sample[0], landform).clamp(0.0, 1.0) * member.factor
                })
                .sum();
            if spot == 0 && hash::unit(mix64(c.seed ^ ACCEPT)) >= most.min(1.0) {
                return None;
            }
            if most <= 0.0 {
                continue;
            }
            model.sample(&[[x, z]], FieldSet::ALL, &mut sample);
            let [column] = sample;
            let here = ground_at(&column, sea);
            let mut chances = [0.0_f64; kinds::REGISTRY.len()];
            for (chance, &m) in chances.iter_mut().zip(&tier.members) {
                let member = &self.members[m];
                let ground = match member.kind.ground() {
                    WonderGround::Lake => WonderGround::Land,
                    other => other,
                };
                if here == Some(ground) {
                    *chance = member.kind.weight(&column, landform).clamp(0.0, 1.0) * member.factor;
                }
            }
            if spot == 0 {
                let total: f64 = chances.iter().sum();
                if hash::unit(mix64(c.seed ^ ACCEPT)) >= total.min(1.0) {
                    return None;
                }
            }
            // The shaped kinds are [`ShapedWonders`]' to site.
            for (chance, &m) in chances.iter_mut().zip(&tier.members) {
                if self.members[m].shape.is_some() {
                    *chance = 0.0;
                }
            }
            for attempt in 0..TRIES {
                let left: f64 = chances.iter().sum();
                if left <= 0.0 {
                    break;
                }
                let salt = PICK ^ (spot * TRIES + attempt);
                let mut pick = hash::unit(mix64(c.seed ^ salt)) * left;
                // The last kind with a chance stands in for rounding past the end.
                let mut chosen = None;
                for (i, chance) in chances.iter().enumerate() {
                    if *chance <= 0.0 {
                        continue;
                    }
                    chosen = Some(i);
                    if pick < *chance {
                        break;
                    }
                    pick -= *chance;
                }
                let Some(i) = chosen else {
                    break;
                };
                if let Some(chance) = chances.get_mut(i) {
                    *chance = 0.0;
                }
                let Some(member) = tier.members.get(i).and_then(|&m| self.members.get(m)) else {
                    break;
                };
                if taken.own.contains(&member.index) {
                    continue;
                }
                // The neighbours only where a wonder fits: siting them samples the model far
                // away.
                if let Some(w) = self.fit(model, member, c, x, z) {
                    let neighbours = taken
                        .neighbours
                        .get_or_insert_with(|| self.neighbour_kinds(model, tier, taken.cell));
                    if !neighbours.contains(&member.index) {
                        return Some(w);
                    }
                }
            }
        }
        None
    }

    /// The wonder of `member` for candidate `c` at `(x, z)`, if its ground is there and no
    /// structure site is in reach of its site radius.
    fn fit(
        &self,
        model: &dyn WorldModel,
        member: &Member,
        c: &Candidate,
        x: i32,
        z: i32,
    ) -> Option<Wonder> {
        let (low, high) = member.sizes;
        let span = f64::from(high - low);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a share of a size range in i32"
        )]
        let drawn = low + ((span + 1.0) * c.size).floor().min(span) as i32;
        let ground = member.kind.ground();
        let (x, z) = match ground {
            WonderGround::Lake => lake_near(model, x, z)?,
            WonderGround::Land | WonderGround::Coast => (x, z),
        };
        // Where the drawn size finds no room, the smallest may.
        let (size, radius) = [drawn, low]
            .into_iter()
            .take(if drawn > low { 2 } else { 1 })
            .map(|size| (size, member.kind.radius(size).max(1)))
            .find(|&(size, r)| {
                ground_fits(model, ground, x, z, r)
                    && !self.near_structure(model, x, z, member.kind.site_radius(size))
            })?;
        Some(Wonder {
            kind: member.index,
            x,
            z,
            size,
            radius,
            seed: mix64(c.seed ^ u64::from(member.index)),
        })
    }

    /// Whether the building ground of a structure lies within the structure clearance of a
    /// footprint of `radius` around `(x, z)`.
    fn near_structure(&self, model: &dyn WorldModel, x: i32, z: i32, radius: i32) -> bool {
        let reach = radius + self.structure_clearance;
        let steps = reach / SITE_SPACING;
        let mut positions = Vec::new();
        for j in -steps..=steps {
            for i in -steps..=steps {
                let (dx, dz) = (i * SITE_SPACING, j * SITE_SPACING);
                if dx * dx + dz * dz <= reach * reach {
                    positions.push([x + dx, z + dz]);
                }
            }
        }
        let mut out = vec![ColumnSample::default(); positions.len()];
        model.sample(&positions, FieldSet::of(&[Field::Site]), &mut out);
        out.iter().any(|s| s.site > 0.0)
    }
}

/// Whether the ground at `(x, z)` and around it within `radius` is what `ground` asks for.
fn ground_fits(model: &dyn WorldModel, ground: WonderGround, x: i32, z: i32, radius: i32) -> bool {
    let sea = crate::as_f32(model.sea_level());
    let mut positions = [[x, z]; 17];
    let half = radius / 2;
    for (i, p) in positions.iter_mut().skip(1).enumerate() {
        let (r, k) = if i < 8 { (radius, i) } else { (half, i - 8) };
        let (dx, dz) = RING[k];
        *p = [x + dx * r / 10, z + dz * r / 10];
    }
    let mut out = [ColumnSample::default(); 17];
    let fields = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River]);
    model.sample(&positions, fields, &mut out);
    let [centre, around @ ..] = out;
    let dry = |s: &ColumnSample| s.water_level <= s.height - 1.0;
    match ground {
        WonderGround::Land => {
            dry(&centre)
                && centre.river <= 0.0
                && around.iter().filter(|s| dry(s)).count() >= DRY_AROUND
        }
        WonderGround::Coast => {
            let depth = sea - centre.height;
            (centre.water_level - sea).abs() < 0.5
                && (1.0..=COAST_DEPTH).contains(&depth)
                && around.iter().any(dry)
                && around
                    .iter()
                    .all(|s| dry(s) || s.water_level - s.height <= COAST_DEEPEST)
        }
        WonderGround::Lake => centre.water_level > centre.height && centre.water_level > sea + 0.5,
    }
}

/// The centre of the lake above sea level nearest to `(x, z)` within [`LAKE_REACH`].
fn lake_near(model: &dyn WorldModel, x: i32, z: i32) -> Option<(i32, i32)> {
    let reach = f64::from(LAKE_REACH);
    let (fx, fz) = (f64::from(x), f64::from(z));
    let area = Bounds {
        x0: fx - reach,
        z0: fz - reach,
        x1: fx + reach,
        z1: fz + reach,
    };
    let mut bodies = WaterBodies::default();
    model.water_bodies(area, &mut bodies);
    let sea = f64::from(model.sea_level());
    let centre = |b: &Bounds| (f64::midpoint(b.x0, b.x1), f64::midpoint(b.z0, b.z1));
    let (cx, cz) = bodies
        .lakes
        .iter()
        .filter(|l| f64::from(l.level) > sea + 0.5)
        .map(|l| centre(&l.bounds))
        .filter(|&(cx, cz)| (cx - fx).hypot(cz - fz) <= reach)
        .min_by(|a, b| {
            (a.0 - fx)
                .hypot(a.1 - fz)
                .total_cmp(&(b.0 - fx).hypot(b.1 - fz))
        })?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "within the lake reach of a block coordinate"
    )]
    Some((cx.round() as i32, cz.round() as i32))
}

/// Eight directions, in tenths of a radius.
const RING: [(i32, i32); 8] = [
    (10, 0),
    (7, 7),
    (0, 10),
    (-7, 7),
    (-10, 0),
    (-7, -7),
    (0, -10),
    (7, -7),
];

/// `v` moved by `by` blocks (at most a cell).
fn offset(v: i32, by: f64) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "at most a cell, an i32")]
    let by = by.round() as i32;
    v.saturating_add(by)
}

/// The ground a column offers a wonder's centre: dry land out of rivers, a shallow sea, or
/// neither.
fn ground_at(column: &ColumnSample, sea: f32) -> Option<WonderGround> {
    let depth = sea - column.height;
    if column.water_level <= column.height - 1.0 && column.river <= 0.0 {
        Some(WonderGround::Land)
    } else if (column.water_level - sea).abs() < 0.5 && (1.0..=COAST_DEPTH).contains(&depth) {
        Some(WonderGround::Coast)
    } else {
        None
    }
}

/// The kinds a candidate may not take: those of its cell's wonders sited before it and, looked
/// up only once one fits, those of its cell's neighbours of a lower parity class.
struct Taken {
    cell: (i32, i32),
    own: Vec<u16>,
    neighbours: Option<Vec<u16>>,
}

/// The parity class of cell `(cx, cz)`: neighbouring cells never share one.
const fn parity(cx: i32, cz: i32) -> i32 {
    (cx & 1) + 2 * (cz & 1)
}

/// The wonders of a world on its model: where they stand ([`Siting`]) and the model they stand
/// on, for the steps and tools that ask without one in hand.
#[derive(Debug)]
pub struct Wonders {
    siting: Arc<Siting>,
    model: Arc<dyn WorldModel>,
}

impl Wonders {
    /// The wonders of `config` with the fantasy dial `fantasy`, drawn from `seed`, on `model`.
    pub fn new(
        config: &WondersConfig,
        fantasy: &FantasyConfig,
        seed: WorldSeed,
        model: Arc<dyn WorldModel>,
    ) -> Self {
        Self::on(Arc::new(Siting::new(config, fantasy, seed)), model)
    }

    /// The wonders of `siting` on `model`.
    pub fn on(siting: Arc<Siting>, model: Arc<dyn WorldModel>) -> Self {
        Self { siting, model }
    }

    /// Where they stand.
    pub fn siting(&self) -> &Arc<Siting> {
        &self.siting
    }

    /// Whether any wonder can stand.
    pub fn any(&self) -> bool {
        self.siting.any()
    }

    /// The kind of [`Wonder::kind`] `index`.
    pub fn kind(&self, index: u16) -> Option<&'static dyn WonderKind> {
        self.siting.kind(index)
    }

    /// Whether wonders of kind `index` ([`Wonder::kind`]) stand in this world.
    pub fn stands(&self, index: u16) -> bool {
        self.siting.stands(index)
    }

    /// The [`Wonder::kind`] of the kind named `name` (`giant_trees`), if there is one.
    pub fn kind_index(name: &str) -> Option<u16> {
        Siting::kind_index(name)
    }

    /// Adds every wonder whose footprint reaches into the blocks `x0..=x1` by `z0..=z1` to
    /// `out`, highlights first, by their cells' order.
    pub fn around(&self, area: [i32; 4], out: &mut Vec<Wonder>) {
        self.siting.around(&*self.model, area, out);
    }

    /// The grid candidates of every tier within the blocks `x0..=x1` by `z0..=z1`: for maps.
    pub fn candidates(&self, area: [i32; 4], out: &mut Vec<Candidate>) {
        self.siting.candidates(area, out);
    }

    /// The spawn's view of the wonders at `(x, z)` ([`Siting::spawn`]).
    pub fn spawn(&self, x: i32, z: i32) -> Option<f64> {
        self.siting.spawn(&*self.model, x, z)
    }
}

impl Clearings for Wonders {
    fn discs(&self, area: [i32; 4], out: &mut [Disc]) -> usize {
        let mut n = 0;
        self.siting.each(&*self.model, area, |w| {
            if self.kind(w.kind).is_some_and(WonderKind::clears)
                && let Some(slot) = out.get_mut(n)
            {
                *slot = Disc {
                    x: w.x,
                    z: w.z,
                    r: w.radius,
                };
                n += 1;
            }
        });
        n
    }
}

#[cfg(test)]
mod tests;
