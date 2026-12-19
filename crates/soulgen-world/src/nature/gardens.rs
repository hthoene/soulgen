//! Rock gardens: rare places crowded with one kind of feature, with paths between them.
//!
//! - **Hoodoo valleys**: dozens of hoodoos and spires in warm, dry badlands, deserts and
//!   savanna plateaus.
//! - **Stone forests**: slender pillars of grey rock standing close, mostly in karst.
//! - **Arch groups**: several arches among spires and boulders in mesas, canyons and plateaus.
//! - **Tor groups**: tors and boulders scattered over hills and moors.
//! - **Tree graveyards**: sun-bleached dead trees and fallen logs in savannas and badlands.
//!
//! A garden lies on a grid of large cells, at most one per cell and inside it; how often cells
//! hold one changes slowly across the world, so some regions have several near each other and
//! others none for kilometres. Inside a garden each chunk holds at most one member, placed
//! anywhere in the chunk; a member too close to a neighbour's of higher rank gives way, so
//! members never touch and paths stay between them. All of it is a pure function of the seed,
//! the configuration and the world model.

use soulgen_config::Problems;
use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_noise::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::sites::{Kind, MAX_RADIUS};

soulgen_config::options! {
    /// Rock gardens: rare places crowded with one kind of feature (hoodoo valleys, stone
    /// forests, arch and tor groups, tree graveyards).
    pub struct GardensOptions {
        /// Whether rock gardens appear at all.
        pub enabled: bool = true;
        /// Side of the square cells, in blocks, each holding at most one garden.
        pub spacing: i32 = 512, 256..=4096;
        /// Smallest radius of a garden, in blocks.
        pub min_radius: i32 = 28, 16..=100;
        /// Largest radius of a garden, in blocks.
        pub max_radius: i32 = 72, 16..=100;
        /// Share of the cells holding a garden where the land suits one best, `0..=1`; it
        /// changes slowly across the world, from none to twice this.
        pub chance: f64 = 0.4, 0.0..=1.0;
        /// Share of the chunks in the middle of a garden holding a member, `0..=1`; fewer
        /// towards its edge.
        pub density: f64 = 0.7, 0.05..=1.0;
        /// Weight of hoodoo valleys among the gardens (0: none).
        pub hoodoo_valleys: f64 = 1.0, 0.0..=4.0;
        /// Weight of stone forests.
        pub stone_forests: f64 = 1.0, 0.0..=4.0;
        /// Weight of arch groups.
        pub arch_groups: f64 = 0.8, 0.0..=4.0;
        /// Weight of tor groups.
        pub tor_groups: f64 = 0.8, 0.0..=4.0;
        /// Weight of tree graveyards.
        pub tree_graveyards: f64 = 0.8, 0.0..=4.0;
    }
}

impl GardensOptions {
    /// Checks the radii against each other and the spacing.
    pub(super) fn rules(&self, at: &str, problems: &mut Problems) {
        if self.min_radius > self.max_radius {
            problems.push(
                at,
                format_args!(
                    "min_radius {} is above max_radius {}",
                    self.min_radius, self.max_radius
                ),
            );
        }
        if self.spacing < 2 * inset(self.max_radius) + 1 {
            problems.push(
                at,
                format_args!(
                    "spacing {} is too small for max_radius {}: at least {}",
                    self.spacing,
                    self.max_radius,
                    2 * inset(self.max_radius) + 1
                ),
            );
        }
    }

    /// The weight of each kind, in the order of [`GardenKind::ALL`].
    fn weights(&self) -> [f64; 5] {
        [
            self.hoodoo_valleys,
            self.stone_forests,
            self.arch_groups,
            self.tor_groups,
            self.tree_graveyards,
        ]
    }
}

/// How far a garden of radius `r` keeps from its cell's border: its members (up to 1.4 `r` out),
/// their ground and the sites they keep off, so that only its own cell's sites and areas see it.
const fn inset(r: i32) -> i32 {
    r * 3 / 2 + 2 * MAX_RADIUS + 8
}

/// A kind of garden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GardenKind {
    /// Hoodoos and spires.
    Hoodoos,
    /// Slender pillars standing close.
    StoneForest,
    /// Arches among spires and boulders.
    Arches,
    /// Tors and boulders.
    Tors,
    /// Dead, bleached trees.
    Graveyard,
}

impl GardenKind {
    /// Every kind, in the order of [`GardensOptions::weights`].
    pub const ALL: [Self; 5] = [
        Self::Hoodoos,
        Self::StoneForest,
        Self::Arches,
        Self::Tors,
        Self::Graveyard,
    ];

    /// Its name in tools.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hoodoos => "hoodoo_valley",
            Self::StoneForest => "stone_forest",
            Self::Arches => "arch_group",
            Self::Tors => "tor_group",
            Self::Graveyard => "tree_graveyard",
        }
    }

    /// Its members: `(share, kind, smallest size, largest size, slender)`; the shares add up
    /// to 1.
    const fn members(self) -> &'static [(f64, Kind, i32, i32, bool)] {
        match self {
            Self::Hoodoos => &[
                (0.85, Kind::Spire, 6, 26, false),
                (0.15, Kind::Spire, 8, 18, true),
            ],
            Self::StoneForest => &[
                (0.85, Kind::Spire, 9, 30, true),
                (0.15, Kind::Tor, 5, 9, false),
            ],
            Self::Arches => &[
                (0.45, Kind::Arch, 9, 16, false),
                (0.35, Kind::Spire, 8, 20, false),
                (0.2, Kind::Boulders, 4, 8, false),
            ],
            Self::Tors => &[
                (0.6, Kind::Tor, 5, 11, false),
                (0.3, Kind::Boulders, 4, 8, false),
                (0.1, Kind::Erratic, 5, 9, false),
            ],
            Self::Graveyard => &[(1.0, Kind::DeadTree, 4, 9, false)],
        }
    }
}

/// Suitability of each kind (in the order of [`GardenKind::ALL`]) by landform.
const LANDFORMS: [(&str, [f64; 5]); 8] = [
    ("plains", [0.0, 0.0, 0.0, 0.3, 1.0]),
    ("hills", [0.0, 0.3, 0.0, 1.0, 0.6]),
    ("mountains", [0.0, 0.5, 0.1, 0.3, 0.0]),
    ("great_peaks", [0.0, 0.2, 0.0, 0.0, 0.0]),
    ("plateaus", [0.6, 0.3, 0.6, 0.7, 0.8]),
    ("mesas", [1.0, 0.0, 1.0, 0.0, 0.5]),
    ("canyons", [1.0, 0.0, 0.8, 0.0, 0.3]),
    ("karst", [0.4, 1.0, 0.5, 0.2, 0.0]),
];

/// Wavelength of the slow change of how often cells hold a garden, in blocks.
const REGION_WAVE: f64 = 2400.0;
/// Wavelength of the waves of a garden's edge, in blocks.
const EDGE_WAVE: f64 = 24.0;
/// Blocks members keep between their grounds.
const GAP: i32 = 2;
/// Gardens kept: those around a few generation fronts.
const GARDEN_CACHE: usize = 64;
/// Members kept: the chunks of a few generation fronts.
const MEMBER_CACHE: usize = 1024;

/// One garden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Garden {
    /// Block X of its centre.
    x: i32,
    /// Block Z of its centre.
    z: i32,
    /// Its radius before the edge waves.
    r: i32,
    /// What it is.
    kind: GardenKind,
    /// Everything random about it.
    seed: u64,
}

impl Garden {
    /// Its radius at `(x, z)`: the edge waves by a fifth.
    fn edge(&self, x: i32, z: i32) -> f64 {
        let wave = gradient2(
            self.seed ^ 0xed9e,
            f64::from(x) / EDGE_WAVE,
            f64::from(z) / EDGE_WAVE,
        );
        f64::from(self.r) * (1.0 + 0.4 * wave.clamp(-1.0, 1.0))
    }
}

/// A member of a garden before the world model is asked about its ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Member {
    pub x: i32,
    pub z: i32,
    pub r: i32,
    pub kind: Kind,
    pub size: i32,
    pub slender: bool,
    /// Its rank against its neighbours: the lower keeps its place.
    rank: u64,
    pub seed: u64,
}

/// The gardens of a world.
#[derive(Debug)]
pub(super) struct Gardens {
    seed: u64,
    spacing: i32,
    radius: (i32, i32),
    chance: f64,
    density: f64,
    weights: [f64; 5],
    /// Per landform index: the suitability of each kind.
    landforms: Vec<[f64; 5]>,
    cells: Cache<(i32, i32), Option<Garden>>,
    pub(super) members: Cache<(i32, i32), Option<super::Site>>,
}

impl Gardens {
    /// The gardens of `options` drawn from `seed`; `None` if switched off.
    pub(super) fn new(options: &GardensOptions, seed: u64, model: &dyn WorldModel) -> Option<Self> {
        let weights = options.weights();
        if !options.enabled || options.chance <= 0.0 || weights.iter().all(|&w| w <= 0.0) {
            return None;
        }
        let landforms = (0..)
            .map_while(|i| model.landform_name(i))
            .map(|name| {
                LANDFORMS
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or([0.0; 5], |&(_, s)| s)
            })
            .collect();
        Some(Self {
            seed,
            spacing: options.spacing,
            radius: (options.min_radius, options.max_radius),
            chance: options.chance,
            density: options.density,
            weights,
            landforms,
            cells: Cache::new(GARDEN_CACHE),
            members: Cache::new(MEMBER_CACHE),
        })
    }

    /// The garden reaching `(x, z)` within `margin` blocks beyond its edge, if any: gardens stay
    /// inside their cells, so only the cell of `(x, z)` can hold it.
    pub(super) fn near(
        &self,
        model: &dyn WorldModel,
        x: i32,
        z: i32,
        margin: i32,
    ) -> Option<Garden> {
        let (gx, gz) = (x.div_euclid(self.spacing), z.div_euclid(self.spacing));
        let g = (*self
            .cells
            .get_or_compute((gx, gz), || self.garden(model, gx, gz)))?;
        let (dx, dz) = (f64::from(x - g.x), f64::from(z - g.z));
        let reach = f64::from(g.r) * 1.4 + f64::from(margin);
        (dx * dx + dz * dz <= reach * reach).then_some(g)
    }

    /// Every garden whose centre lies in the blocks `x0..=x1` by `z0..=z1`: `(x, z, radius,
    /// kind)`.
    pub(super) fn within(
        &self,
        model: &dyn WorldModel,
        [x0, z0, x1, z1]: [i32; 4],
    ) -> Vec<(i32, i32, i32, GardenKind)> {
        let cells = |a: i32, b: i32| a.div_euclid(self.spacing)..=b.div_euclid(self.spacing);
        let mut out = Vec::new();
        for gz in cells(z0, z1) {
            for gx in cells(x0, x1) {
                if let Some(g) = *self
                    .cells
                    .get_or_compute((gx, gz), || self.garden(model, gx, gz))
                    && (x0..=x1).contains(&g.x)
                    && (z0..=z1).contains(&g.z)
                {
                    out.push((g.x, g.z, g.r, g.kind));
                }
            }
        }
        out
    }

    /// The garden of cell `(gx, gz)` from the seed and the world model.
    fn garden(&self, model: &dyn WorldModel, gx: i32, gz: i32) -> Option<Garden> {
        let h = hash::at2(self.seed, gx, gz);
        let (lo, hi) = self.radius;
        let r = lo
            + i32::try_from(mix64(h ^ 0x7ad) % u64::try_from(hi - lo + 1).unwrap_or(1))
                .unwrap_or(0);
        let inset = inset(r);
        let span = u64::try_from(self.spacing - 2 * inset).unwrap_or(0).max(1);
        let x = gx * self.spacing + inset + i32::try_from(h % span).unwrap_or(0);
        let z = gz * self.spacing + inset + i32::try_from((h >> 24) % span).unwrap_or(0);
        // Some regions have gardens near each other, others none for long stretches.
        let region = 1.0
            + 2.0
                * gradient2(
                    self.seed ^ 0x2e61,
                    f64::from(x) / REGION_WAVE,
                    f64::from(z) / REGION_WAVE,
                );
        let draw = hash::unit(mix64(h ^ 0xd1a));
        if draw >= self.chance * region.clamp(0.0, 2.0) {
            return None;
        }
        let mut sample = [ColumnSample::default()];
        let fields = FieldSet::of(&[
            Field::Height,
            Field::WaterLevel,
            Field::Landform,
            Field::Temperature,
            Field::Humidity,
        ]);
        model.sample(&[[x, z]], fields, &mut sample);
        let [column] = sample;
        if column.water_level > column.height - 1.0 {
            return None;
        }
        let suits = self
            .landforms
            .get(usize::from(column.landform))
            .copied()
            .unwrap_or([0.0; 5]);
        let c = column.climate;
        let dry = c.temperature > 0.2 && c.humidity < 0.0;
        let mut weights = [0.0; 5];
        for (i, kind) in GardenKind::ALL.into_iter().enumerate() {
            let needs_dry = matches!(kind, GardenKind::Hoodoos | GardenKind::Graveyard);
            if let (Some(w), Some(&s), Some(&o)) =
                (weights.get_mut(i), suits.get(i), self.weights.get(i))
                && (dry || !needs_dry)
            {
                *w = s * o;
            }
        }
        let total: f64 = weights.iter().sum();
        // The best-suited land holds gardens at the full chance, other land fewer.
        if total <= 0.0 || draw >= self.chance * region.clamp(0.0, 2.0) * total.min(1.0) {
            return None;
        }
        let mut pick = hash::unit(mix64(h ^ 0x6a2d)) * total;
        let mut kind = GardenKind::Tors;
        for (k, w) in GardenKind::ALL.into_iter().zip(weights) {
            if w > 0.0 {
                kind = k;
                if pick < w {
                    break;
                }
                pick -= w;
            }
        }
        Some(Garden {
            x,
            z,
            r,
            kind,
            seed: mix64(h ^ 0x9a4d),
        })
    }

    /// The member chunk `(cx, cz)` of garden `g` may hold, before its neighbours and the world
    /// model are asked.
    pub(super) fn candidate(&self, g: &Garden, cx: i32, cz: i32) -> Option<Member> {
        let h = hash::at2(g.seed, cx, cz);
        let x = cx * 16 + i32::try_from(h % 16).unwrap_or(0);
        let z = cz * 16 + i32::try_from((h >> 8) % 16).unwrap_or(0);
        let (dx, dz) = (f64::from(x - g.x), f64::from(z - g.z));
        let d = (dx * dx + dz * dz).sqrt();
        let edge = g.edge(x, z);
        if d >= edge {
            return None;
        }
        let t = d / edge;
        if hash::unit(mix64(h ^ 0x0de5)) >= self.density * (1.0 - 0.5 * t * t) {
            return None;
        }
        let mut pick = hash::unit(mix64(h ^ 0x4e3b));
        let members = g.kind.members();
        let &(_, kind, lo, hi, slender) = members
            .iter()
            .find(|m| {
                let hit = pick < m.0;
                pick -= m.0;
                hit
            })
            .or(members.last())?;
        // Larger in the middle of the garden, smaller towards its edge.
        let u = hash::unit(mix64(h ^ 0x512e));
        let size = f64::from(lo) + f64::from(hi - lo + 1) * u * (1.0 - 0.6 * t);
        #[expect(clippy::cast_possible_truncation, reason = "sizes stay below 33")]
        let size = (size.floor() as i32).clamp(lo, hi);
        Some(Member {
            x,
            z,
            r: kind.radius(size, slender),
            kind,
            size,
            slender,
            rank: mix64(h ^ 0x7a2c),
            seed: mix64(h ^ 0x0b0d),
        })
    }

    /// Whether member `m` of chunk `(cx, cz)` keeps its place: no neighbour of a lower rank
    /// stands too close.
    pub(super) fn keeps_place(&self, g: &Garden, m: &Member, cx: i32, cz: i32) -> bool {
        // Members of chunks three apart stand more than twice the largest radius apart.
        for dz in -2..=2 {
            for dx in -2..=2 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let Some(n) = self.candidate(g, cx + dx, cz + dz) else {
                    continue;
                };
                let (ex, ez) = (n.x - m.x, n.z - m.z);
                let reach = n.r + m.r + GAP;
                if ex * ex + ez * ez < reach * reach && n.rank < m.rank {
                    return false;
                }
            }
        }
        true
    }
}
