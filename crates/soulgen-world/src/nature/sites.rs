//! Where rock features stand: one candidate per 48-block cell at most, kept inside its cell, of
//! a kind and size drawn by the landform there. A pure function of the seed, the configuration
//! and the world model: the same whichever chunk asks.

use std::sync::Arc;

use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::tree::{Clearings, Disc};
use soulgen_noise::hash::{self, mix64};

use super::NatureConfig;
use super::gardens::{GardenKind, Gardens};

/// Blocks per cell side: three chunks.
pub(super) const CELL: i32 = 48;
/// The largest radius of a feature, in blocks.
pub(super) const MAX_RADIUS: i32 = 12;
/// How far a site keeps from its cell's border: its radius and the ground it looks at.
const INSET: i32 = MAX_RADIUS + 2;
/// How far beyond its radius a feature keeps from the building ground of structures.
const SITE_MARGIN: i32 = 4;
/// Cells whose site is kept: those around a few generation fronts. Each entry holds one
/// `Option<Site>` (about 56 bytes) besides the cache's own 64.
const CACHE_CAPACITY: usize = 256;
/// Chunks per cell.
const CHUNKS_PER_CELL: f64 = 9.0;

/// A kind of rock feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A group of half-sunk boulders.
    Boulders,
    /// A lone big boulder.
    Erratic,
    /// Stacked rock slabs.
    Tor,
    /// A rock needle or hoodoo.
    Spire,
    /// A natural arch.
    Arch,
    /// Broken rock below a cliff.
    Scree,
    /// Termite mounds of savannas.
    Mounds,
    /// A dead, bleached tree: only in tree graveyards ([`super::gardens`]).
    DeadTree,
}

impl Kind {
    /// Every kind, in the order of [`NatureConfig::features`].
    pub const ALL: [Self; 7] = [
        Self::Boulders,
        Self::Erratic,
        Self::Tor,
        Self::Spire,
        Self::Arch,
        Self::Scree,
        Self::Mounds,
    ];

    /// Its section's name in the configuration.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Boulders => "boulders",
            Self::Erratic => "erratics",
            Self::Tor => "tors",
            Self::Spire => "spires",
            Self::Arch => "arches",
            Self::Scree => "scree",
            Self::Mounds => "mounds",
            Self::DeadTree => "dead_trees",
        }
    }

    /// The sizes it may have, in blocks: what fits [`MAX_RADIUS`].
    pub const fn sizes(self) -> (i32, i32) {
        match self {
            Self::Boulders => (2, 10),
            Self::Erratic | Self::Tor => (3, 14),
            Self::Spire => (5, 32),
            Self::Arch => (8, 18),
            Self::Scree => (4, 12),
            Self::Mounds => (2, 9),
            Self::DeadTree => (3, 10),
        }
    }

    /// The radius of the ground a feature of `size` covers; `slender` spires are thinner.
    pub(super) fn radius(self, size: i32, slender: bool) -> i32 {
        let r = match self {
            // The largest boulder and smaller ones around it.
            Self::Boulders => size * 3 / 4 + 2,
            Self::Erratic => size / 2 + 2,
            // Tors: slabs of about half the height wide and loose blocks around them.
            Self::Tor | Self::Arch => size / 2 + 3,
            // A base of up to 2.4 blocks, leaning up to a sixteenth of the height.
            Self::Spire if slender => 3 + size / 10,
            // A base of up to 3.5 blocks, leaning up to an eighth of the height.
            Self::Spire => 5 + size / 8,
            Self::Scree => size,
            // The largest mound and smaller ones around it.
            Self::Mounds => size / 2 + 4,
            // A trunk, short branches and a fallen log beside it.
            Self::DeadTree => 7,
        };
        r.clamp(2, MAX_RADIUS)
    }
}

/// Weights of the kinds (in the order of [`Kind::ALL`]) by landform, and a factor on the range
/// of sizes of boulders, erratics and tors: rugged landforms have more and larger rocks. Mounds
/// grow only in the climate of savannas ([`savanna`]).
const LANDFORMS: [(&str, [f64; 7], f64); 11] = [
    ("plains", [0.35, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], 0.6),
    ("hills", [0.7, 0.4, 1.0, 0.0, 0.0, 0.25, 0.8], 0.8),
    ("mountains", [1.0, 0.0, 0.3, 0.6, 0.1, 1.0, 0.0], 1.0),
    ("great_peaks", [0.6, 0.0, 0.0, 0.8, 0.0, 1.0, 0.0], 1.0),
    ("plateaus", [0.5, 0.1, 0.7, 0.3, 0.6, 0.6, 1.0], 0.9),
    ("mesas", [0.3, 0.0, 0.0, 1.0, 1.0, 0.7, 0.3], 0.9),
    ("canyons", [0.4, 0.0, 0.0, 0.8, 0.8, 0.8, 0.3], 0.9),
    ("karst", [0.5, 0.0, 0.3, 1.0, 0.7, 0.3, 0.3], 0.8),
    ("escarpments", [0.6, 0.2, 0.8, 0.2, 0.3, 0.9, 0.8], 0.9),
    ("tepuis", [0.5, 0.0, 0.4, 0.6, 0.4, 0.8, 0.3], 0.9),
    ("dunes", [0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 0.5),
];
/// Weights and size factor of a landform not in [`LANDFORMS`].
const OTHER_LANDFORM: ([f64; 7], f64) = ([0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.8], 0.8);

/// How blocky rocks are on a landform of size `factor`: mountains and peaks have angular rocks,
/// plains round ones.
fn blocky(factor: f64) -> f64 {
    (1.0 - (1.0 - factor) * 2.5).clamp(0.0, 1.0)
}

/// Blocks a garden's members keep from the sites of the cells around it.
const GAP: i32 = 4;

/// Whether a column has the climate of savannas in Vanilla's biome table: warm and dry.
fn savanna(column: &ColumnSample) -> bool {
    let c = column.climate;
    (0.2..0.55).contains(&c.temperature) && c.humidity < -0.1
}

/// One rock feature to grow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site {
    /// Block X of its centre.
    pub x: i32,
    /// Block Z of its centre.
    pub z: i32,
    /// The radius of the ground it covers.
    pub r: i32,
    /// What it is.
    pub kind: Kind,
    /// Its size in blocks (see [`NatureConfig`]).
    pub size: i32,
    /// How blocky its rocks are, `0` round to `1` box-like: from the landform.
    pub blocky: f64,
    /// Whether a spire is a slender pillar of a stone forest.
    pub slender: bool,
    /// Everything random about it comes from here.
    pub seed: u64,
}

/// The rock feature sites of a world.
#[derive(Debug)]
pub struct Sites {
    model: Arc<dyn WorldModel>,
    seed: u64,
    /// Per landform index: the chance of each kind per cell and the size factor.
    landforms: Vec<([f64; 7], f64)>,
    /// The chances of a landform the model does not name.
    other: ([f64; 7], f64),
    /// The highest summed chance of any landform: cells drawing above it hold nothing.
    most: f64,
    /// Smallest and largest size of each kind.
    sizes: [(i32, i32); 7],
    /// The site of each cell asked for lately: every chunk around a cell asks for it.
    cache: Cache<(i32, i32), Option<Site>>,
    /// Ground no feature stands on: the wonders' footprints.
    keep_off: Option<Arc<dyn Clearings>>,
    /// Rock gardens, whose members take the place of the sites of their cells.
    gardens: Option<Gardens>,
}

impl Sites {
    /// The sites of the rock features of `config`, drawn from `seed`, on `model`.
    pub fn new(config: &NatureConfig, seed: u64, model: Arc<dyn WorldModel>) -> Self {
        let features = config.features();
        let chances = |(weights, factor): ([f64; 7], f64)| {
            let mut out = [0.0; 7];
            for ((o, w), (_, options)) in out.iter_mut().zip(weights).zip(features) {
                if options.enabled {
                    *o = w * options.frequency * CHUNKS_PER_CELL / 100.0;
                }
            }
            // At most one feature per cell: where the kinds ask for more, each keeps its share.
            let total: f64 = out.iter().sum();
            if total > 1.0 {
                out = out.map(|c| c / total);
            }
            (out, factor)
        };
        let landforms: Vec<([f64; 7], f64)> = (0..)
            .map_while(|i| model.landform_name(i))
            .map(|name| {
                let row = LANDFORMS
                    .iter()
                    .find(|(n, _, _)| *n == name)
                    .map_or(OTHER_LANDFORM, |&(_, w, f)| (w, f));
                chances(row)
            })
            .collect();
        let other = chances(OTHER_LANDFORM);
        let most = landforms
            .iter()
            .chain([&other])
            .map(|(c, _)| c.iter().sum::<f64>())
            .fold(0.0, f64::max)
            .min(1.0);
        let gardens = Gardens::new(
            &config.gardens,
            hash::derive(seed, "gardens"),
            model.as_ref(),
        );
        Self {
            model,
            seed,
            landforms,
            other,
            most,
            sizes: features.map(|(_, o)| (o.min_size, o.max_size)),
            cache: Cache::new(CACHE_CAPACITY),
            keep_off: None,
            gardens,
        }
    }

    /// The sites, none of them on `ground` (the wonders' footprints).
    #[must_use]
    pub fn keeping_off(self, ground: Arc<dyn Clearings>) -> Self {
        Self {
            keep_off: Some(ground),
            ..self
        }
    }

    /// Whether any site can exist.
    pub fn any(&self) -> bool {
        self.most > 0.0 || self.gardens.is_some()
    }

    /// The site of cell `(gx, gz)`, if it holds one.
    pub fn site(&self, gx: i32, gz: i32) -> Option<Site> {
        *self.cache.get_or_compute((gx, gz), || self.compute(gx, gz))
    }

    /// The site of cell `(gx, gz)` from the seed and the world model.
    fn compute(&self, gx: i32, gz: i32) -> Option<Site> {
        let h = hash::at2(self.seed, gx, gz);
        let draw = hash::unit(mix64(h ^ 0x517e));
        if draw >= self.most {
            return None;
        }
        let span = u64::try_from(CELL - 2 * INSET + 1).unwrap_or(1);
        let x = gx * CELL + INSET + i32::try_from(h % span).unwrap_or(0);
        let z = gz * CELL + INSET + i32::try_from((h >> 20) % span).unwrap_or(0);
        // Gardens hold their own members.
        if self.gardens.as_ref().is_some_and(|g| {
            g.near(self.model.as_ref(), x, z, 2 * MAX_RADIUS + GAP)
                .is_some()
        }) {
            return None;
        }
        let mut sample = [ColumnSample::default()];
        let fields = FieldSet::of(&[
            Field::Height,
            Field::WaterLevel,
            Field::River,
            Field::Landform,
            Field::Site,
        ]);
        self.model.sample(&[[x, z]], fields, &mut sample);
        let [column] = sample;
        if column.river > 0.0 || column.water_level > column.height - 1.0 || column.site > 0.0 {
            return None;
        }
        let (chances, factor) = self
            .landforms
            .get(usize::from(column.landform))
            .copied()
            .unwrap_or(self.other);
        let mut pick = draw;
        let mut chosen = None;
        for (kind, chance) in Kind::ALL.into_iter().zip(chances) {
            if pick < chance {
                chosen = Some(kind);
                break;
            }
            pick -= chance;
        }
        let kind = chosen?;
        if kind == Kind::Mounds {
            let fields = FieldSet::of(&[Field::Temperature, Field::Humidity]);
            let mut climate = [ColumnSample::default()];
            self.model.sample(&[[x, z]], fields, &mut climate);
            if !savanna(&climate[0]) {
                return None;
            }
        }
        let i = Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0);
        let (low, high) = self.sizes.get(i).copied().unwrap_or((3, 6));
        // The landform's factor narrows the range above the smallest size: gentle land has
        // smaller rocks, but none too small to see.
        let mut above = f64::from(high - low + 1) * hash::unit(mix64(h ^ 0x5123));
        if matches!(kind, Kind::Boulders | Kind::Erratic | Kind::Tor) {
            above *= factor;
        }
        let size = f64::from(low) + above;
        #[expect(clippy::cast_possible_truncation, reason = "sizes stay below 33")]
        let size = (size.floor() as i32).clamp(low, high);
        let r = kind.radius(size, false);
        if self.kept_off(x, z, r) || self.on_structure_site(x, z, r + SITE_MARGIN) {
            return None;
        }
        Some(Site {
            x,
            z,
            r,
            kind,
            size,
            blocky: blocky(factor),
            slender: false,
            seed: mix64(h ^ 0x0b0d),
        })
    }

    /// Whether a feature of radius `r` at `(x, z)` would reach ground it keeps off.
    fn kept_off(&self, x: i32, z: i32, r: i32) -> bool {
        self.keep_off.as_ref().is_some_and(|ground| {
            let mut discs = [Disc::default(); 4];
            let n = ground.discs([x - r, z - r, x + r, z + r], &mut discs);
            discs
                .get(..n)
                .unwrap_or(&[])
                .iter()
                .any(|d| d.near(x, z, r))
        })
    }

    /// The member of a rock garden whose centre lies in chunk `(cx, cz)`, if any.
    fn member(&self, cx: i32, cz: i32) -> Option<Site> {
        let gardens = self.gardens.as_ref()?;
        let model = self.model.as_ref();
        let garden = gardens.near(model, cx * 16 + 8, cz * 16 + 8, 12)?;
        *gardens.members.get_or_compute((cx, cz), || {
            let m = gardens.candidate(&garden, cx, cz)?;
            if !gardens.keeps_place(&garden, &m, cx, cz) {
                return None;
            }
            let mut sample = [ColumnSample::default()];
            let fields = FieldSet::of(&[
                Field::Height,
                Field::WaterLevel,
                Field::River,
                Field::Landform,
                Field::Site,
            ]);
            model.sample(&[[m.x, m.z]], fields, &mut sample);
            let [column] = sample;
            if column.river > 0.0
                || column.water_level > column.height - 1.0
                || column.site > 0.0
                || self.kept_off(m.x, m.z, m.r)
                || self.on_structure_site(m.x, m.z, m.r + SITE_MARGIN)
            {
                return None;
            }
            let factor = self
                .landforms
                .get(usize::from(column.landform))
                .map_or(self.other.1, |l| l.1);
            Some(Site {
                x: m.x,
                z: m.z,
                r: m.r,
                kind: m.kind,
                size: m.size,
                blocky: blocky(factor),
                slender: m.slender,
                seed: m.seed,
            })
        })
    }

    /// Whether a structure's building ground reaches the ring of radius `reach` around
    /// `(x, z)` (the centre is checked with the other fields).
    fn on_structure_site(&self, x: i32, z: i32, reach: i32) -> bool {
        let diagonal = reach * 7 / 10;
        let ring = [
            [reach, 0],
            [diagonal, diagonal],
            [0, reach],
            [-diagonal, diagonal],
            [-reach, 0],
            [-diagonal, -diagonal],
            [0, -reach],
            [diagonal, -diagonal],
        ]
        .map(|[dx, dz]| [x + dx, z + dz]);
        let mut out = [ColumnSample::default(); 8];
        self.model
            .sample(&ring, FieldSet::of(&[Field::Site]), &mut out);
        out.iter().any(|c| c.site > 0.0)
    }

    /// Every rock garden whose centre lies in the blocks `x0..=x1` by `z0..=z1`: `(x, z, radius,
    /// kind)`.
    pub fn gardens(&self, area: [i32; 4]) -> Vec<(i32, i32, i32, GardenKind)> {
        self.gardens
            .as_ref()
            .map_or_else(Vec::new, |g| g.within(self.model.as_ref(), area))
    }

    /// Whether `site` is a member of a rock garden.
    pub fn in_garden(&self, site: &Site) -> bool {
        self.member(site.x.div_euclid(16), site.z.div_euclid(16)) == Some(*site)
    }

    /// The site whose centre lies in chunk `(cx, cz)`, if any.
    pub fn of_chunk(&self, cx: i32, cz: i32) -> Option<Site> {
        if let Some(site) = self.member(cx, cz) {
            return Some(site);
        }
        let site = self.site((cx * 16).div_euclid(CELL), (cz * 16).div_euclid(CELL))?;
        (site.x.div_euclid(16) == cx && site.z.div_euclid(16) == cz).then_some(site)
    }

    /// Every site of the cells reaching into the blocks `x0..=x1` by `z0..=z1`, by the cells'
    /// order.
    pub fn around(&self, [x0, z0, x1, z1]: [i32; 4]) -> impl Iterator<Item = Site> + '_ {
        let cells =
            |a: i32, b: i32| (a - MAX_RADIUS).div_euclid(CELL)..=(b + MAX_RADIUS).div_euclid(CELL);
        let xs = cells(x0, x1);
        let chunks =
            |a: i32, b: i32| (a - MAX_RADIUS).div_euclid(16)..=(b + MAX_RADIUS).div_euclid(16);
        let cxs = chunks(x0, x1);
        // Members only where a garden is near the area: the garden cells of its corners.
        let reach = (x1 - x0).max(z1 - z0) + 2 * MAX_RADIUS;
        let gardens = self.gardens.as_ref().is_some_and(|g| {
            [[x0, z0], [x1, z0], [x0, z1], [x1, z1]]
                .iter()
                .any(|&[x, z]| g.near(self.model.as_ref(), x, z, reach).is_some())
        });
        let members = chunks(z0, z1)
            .filter(move |_| gardens)
            .flat_map(move |cz| cxs.clone().map(move |cx| (cx, cz)))
            .filter_map(|(cx, cz)| self.member(cx, cz));
        cells(z0, z1)
            .flat_map(move |gz| xs.clone().map(move |gx| (gx, gz)))
            .filter_map(|(gx, gz)| self.site(gx, gz))
            .chain(members)
            .filter(move |s| {
                s.x + s.r >= x0 && s.x - s.r <= x1 && s.z + s.r >= z0 && s.z - s.r <= z1
            })
    }
}

impl Clearings for Sites {
    fn discs(&self, [x0, z0, x1, z1]: [i32; 4], out: &mut [Disc]) -> usize {
        // The ragged edges of the largest sites' clearings reach beyond their radius.
        let spread = MAX_RADIUS / 3;
        let area = [x0 - spread, z0 - spread, x1 + spread, z1 + spread];
        let mut n = 0;
        for (site, slot) in self.around(area).zip(out.iter_mut()) {
            *slot = Disc {
                x: site.x,
                z: site.z,
                r: site.r,
                seed: site.seed,
            };
            n += 1;
        }
        n
    }
}
