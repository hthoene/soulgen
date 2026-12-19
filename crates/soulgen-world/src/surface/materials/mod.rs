//! Wonder surfaces (`docs/design/fantasy-nature.md`, W2-c): the materials the surface hook
//! paints where the landscape turns spectacular. Vivid strata band the cliffs of rugged regions;
//! glacier tongues of packed and blue ice fill the stream valleys of cold mountains; hexagonal
//! basalt columns step into the sea along some cold and temperate coasts; and the wonders wear
//! their rock: volcanoes tuff slopes, basalt flows and a blackstone crater, hot springs calcite
//! sinter with dripstone, sea stacks of cool coasts basalt columns.
//!
//! Like the rest of the hook, it replaces only the soil, sand, gravel and stone the built-in
//! rules left at the surface, and in glaciers and on basalt stepping stones the water of streams
//! and shallow seas with solid blocks (which never lets water spill), so every biome keeps its own
//! blocks. It places no ore and no lava, obsidian only as the crust of lava already there. The
//! shapes (cones, stacks, pools) belong to the landforms, sculpts and populate objects.

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_config::{Problems, Section};
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::pos::ChunkPos;
use soulgen_core::scratch::LATTICE_FIELDS;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::Lobes;
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash::{self, PRIME_Y, lattice, mix64};

use self::blocks::Blocks;
use super::palette::Rock;
use super::{
    ALPINE_BLOCKS, COLD, CONTINENTALNESS, Column, SCULPTED_BLOCKS, SIDE, TEMPERATURE, floor,
    patches, to_i32,
};
use crate::continents::coast_blocks;
use crate::terrain::{self, HEIGHT};
use crate::wonders::{Wonder, Wonders};

mod blocks;

soulgen_config::options! {
    /// Wonder surfaces: vivid strata, glacier tongues, basalt-column coasts and the rock of the
    /// wonders, painted over the biomes' ground.
    pub struct MaterialsConfig {
        /// About the share of rugged land (mountains, canyons, mesas) whose cliffs show vivid
        /// strata: bands of terracotta, granite, calcite, tuff and dripstone instead of the plain
        /// layers of their climate. 0 none.
        pub vivid_strata: f64 = 0.4, 0.0..=1.0;
        /// About the share of the stream valleys of cold mountains that hold a glacier tongue:
        /// packed ice over the stream with a core of blue ice and crevasses, down to where it
        /// melts. 0 none.
        pub glaciers: f64 = 0.5, 0.0..=1.0;
        /// The lowest a glacier tongue reaches in snowy land, in blocks above the sea: many end
        /// up to 40 blocks higher, and in milder cold land 40 blocks higher still.
        pub glacier_end_blocks: i32 = 25, 0..=320;
        /// About the share of the coasts of cold and temperate land where hexagonal basalt
        /// columns step into the sea (a fantasy element: times the fantasy intensity, none
        /// without fantasy). 0 none.
        pub basalt_coasts: f64 = 0.12, 0.0..=1.0;
        /// Whether wonders wear their rock: volcanoes tuff slopes, basalt flows and a blackstone
        /// crater, hot springs calcite sinter, the sea stacks of cool coasts basalt columns.
        pub wonders: bool = true;
    }
}

impl Section for MaterialsConfig {
    const NAME: &'static str = "surface.materials";

    fn rules(&self, _: &mut Problems) {}
}

/// Index of the erosion field in [`terrain::FIELDS`].
const EROSION: usize = 4;
const _: () = assert!(matches!(
    terrain::FIELDS[EROSION],
    soulgen_core::field::Field::Erosion
));

/// Size of the regions of vivid strata, blocks (the detail octave is [`patches::DETAIL`] times
/// smaller).
const STRATA_BLOCKS: f64 = 480.0;
/// How much rugged land (low erosion) favours vivid strata, in patch noise per unit of erosion.
const STRATA_RUGGED: f64 = 0.15;
/// Thickness of the thinnest vivid stratum, blocks; strata join into bands of up to four.
const STRATUM_BLOCKS: f64 = 2.0;

/// How far around a point the ground is compared with it to find valleys, blocks.
const VALLEY_RING_BLOCKS: i32 = 40;
/// How many blocks lower than the ground around it a point lies where a glacier begins to
/// fill its valley, and where it fills it fully.
const VALLEY_DEPTH: (f32, f32) = (3.0, 15.0);
/// The steepest ground a glacier lies on, in blocks of rise per block.
const GLACIER_SLOPE: f32 = 1.5;
/// How far below its threshold the glacier noise at a chunk's centre may lie for a column of
/// the chunk to lie above it.
const GLACIER_MARGIN: f64 = 0.15;
/// Below this temperature valleys are cold enough for glaciers at any height (Vanilla's taiga
/// and snowy levels); elsewhere from [`ALPINE_BLOCKS`] plus [`GLACIER_ALPINE_BLOCKS`], but
/// never from [`GLACIER_WARM`] up.
const GLACIER_COLD: f32 = -0.15;
/// From this temperature no glacier lies at any height: Vanilla's warm and hot levels, whose
/// high land is snowless (stony peaks, jungles and savannas on tepuis).
const GLACIER_WARM: f32 = 0.2;
/// See [`GLACIER_COLD`].
const GLACIER_ALPINE_BLOCKS: i32 = 20;
/// Size of the regions with and without glaciers, blocks.
const GLACIER_BLOCKS: f64 = 360.0;
/// How much higher than `glacier_end_blocks` tongues may end, blocks, and over how many blocks
/// that varies.
const GLACIER_END_VARIATION: (f64, f64) = (40.0, 700.0);
/// How much higher tongues end in milder cold land than in snowy land, blocks.
const GLACIER_MILD_BLOCKS: f64 = 40.0;
/// Over how many blocks of height a tongue thins out to its snout.
const SNOUT_BLOCKS: f64 = 16.0;
/// How much the ice bulges above the ground at a tongue's middle, blocks.
const BULGE_BLOCKS: f64 = 3.0;
/// Size of the crevasse pattern, blocks, and the width of a crevasse in noise.
const CREVASSES: (f64, f64) = (11.0, 0.05);
/// Size of the patches of blue ice in a tongue's core, blocks.
const BLUE_ICE_BLOCKS: f64 = 7.0;

/// Above this temperature coasts get no basalt columns.
const BASALT_WARM: f32 = 0.2;
/// How far inland basalt columns reach from the coast, blocks.
const BASALT_REACH: f64 = 28.0;
/// How high above the sea the columns of a coast stand at most, blocks.
const BASALT_HEIGHT: i32 = 24;
/// The deepest water basalt stepping stones rise from, blocks.
const BASALT_DEPTH: i32 = 3;
/// Size of the stretches of coast with and without basalt, blocks.
const BASALT_BLOCKS: f64 = 220.0;
/// Width of a hexagonal basalt column across its flats, blocks.
const HEX_BLOCKS: f64 = 3.0;
/// Size of the clusters of basalt stepping stones, blocks.
const STONE_BLOCKS: f64 = 18.0;
/// How far the outlines of the clusters of stepping stones are warped, blocks.
const STONE_WARP: f64 = 8.0;
/// Cluster noise above which stepping stones rise, at the heart of a basalt coast and where it
/// fades (so the stones thin out there).
const STONE_THRESHOLD: (f64, f64) = (0.1, 0.35);
/// How much each hexagonal column's own height varies, in cluster noise.
const STONE_JITTER: f64 = 0.16;
/// Blocks a stepping stone rises per unit of cluster noise above the threshold; the lowest stay
/// a block under the water.
const STONE_RISE: f64 = 9.0;
/// The most blocks a stepping stone stands above the water.
const STONE_HEIGHT: i32 = 3;

/// How far the edge of a region (of strata, glaciers, basalt) fades, in noise above its
/// threshold.
const EDGE: f64 = 0.08;
/// Blocks of material a wonder lays down from the top.
const WONDER_DEPTH: i32 = 3;
/// How many unit circles the flow noise of a volcano runs round: more gives more, narrower
/// lava-rock flows.
const FLOW_RING: f64 = 2.6;
/// How far a painted wonder's outline swings in, a share of its radius.
const EDGE_SWING: f64 = 0.15;
/// How much the flows bend with the distance from the crater, in noise per radius.
const FLOW_BEND: f64 = 1.4;
/// Flow noise from which a volcano's slope is a basalt flow, and its smooth core.
const FLOW: (f64, f64) = (0.3, 0.5);
/// Share of a flow's core columns with a magma block, on the upper slopes.
const MAGMA: f64 = 0.04;
/// Size of the dripstone patches in sinter, blocks.
const SINTER_BLOCKS: f64 = 6.0;
/// The most painted wonders around one chunk.
const MAX_NEAR: usize = 8;

/// How a wonder kind is painted.
#[derive(Debug, Clone, Copy)]
enum Paint {
    /// Blackstone crater out to `crater`, tuff slopes and basalt flows out to `foot` (in halves
    /// of the wonder's size).
    Volcano { crater: f64, foot: f64 },
    /// Calcite sinter with dripstone, rims around its pools.
    Sinter,
    /// Basalt columns on the steep rock of cool coasts.
    Stacks,
}

/// A column's place on a volcano: its distance from the centre (`rr`), the crater's and the
/// foot's in halves of the volcano's size, and the flow noise there (lava-rock flows above
/// [`FLOW`]).
#[derive(Debug, Clone, Copy)]
struct Cone {
    rr: f64,
    crater: f64,
    foot: f64,
    flow: f64,
}

/// The kinds with a paint, by name.
const PAINTS: [(&str, Paint); 4] = [
    (
        "volcanoes",
        Paint::Volcano {
            crater: 0.22,
            foot: 0.95,
        },
    ),
    (
        "caldera_lake",
        Paint::Volcano {
            crater: 0.8,
            foot: 1.0,
        },
    ),
    ("hot_springs", Paint::Sinter),
    ("sea_stacks", Paint::Stacks),
];

thread_local! {
    /// The wonders around the chunk in hand, reused across calls.
    static FOUND: RefCell<Vec<Wonder>> = const { RefCell::new(Vec::new()) };
}

/// The painted wonders around one chunk.
#[derive(Debug, Default)]
pub(super) struct Near {
    list: [Option<(Wonder, Paint)>; MAX_NEAR],
    /// How many blocks lower than the ground around them the chunk's four corners lie (X
    /// fastest), where a glacier may lie in it.
    valley: Option<[f32; 4]>,
}

impl Near {
    fn iter(&self) -> impl Iterator<Item = &(Wonder, Paint)> {
        self.list.iter().map_while(Option::as_ref)
    }
}

/// How the bare rock of a cliff is layered instead of its climate's plain layers.
#[derive(Debug, Clone, Copy)]
pub(super) enum Strata {
    /// Vivid bands of the climate's colours.
    Vivid(Rock),
    /// Hexagonal basalt columns.
    Columns,
}

/// The wonders of a world with the paints of their kinds by index.
type Painted = (Arc<Wonders>, Vec<(u16, Paint)>);

/// Paints the wonder surfaces for the surface hook.
#[derive(Debug)]
pub(crate) struct Materials {
    config: MaterialsConfig,
    sea_level: i32,
    blocks: Blocks,
    /// The painted kinds of the world's wonders by their index; `None` without wonders.
    wonders: Option<Painted>,
    seeds: Seeds,
    /// Noise thresholds of the regions of vivid strata, glaciers and basalt coasts; above 1
    /// where switched off.
    strata: f64,
    glaciers: f64,
    basalt: f64,
}

/// The seeds of the wonder surfaces' noises.
#[derive(Debug)]
struct Seeds {
    strata: [u64; 3],
    glacier: [u64; 5],
    basalt: [u64; 4],
}

impl Materials {
    /// The wonder surfaces of `config` with the fantasy factor `fantasy` (on basalt coasts),
    /// painting `wonders`; `None` when every part is off.
    pub(crate) fn new(
        config: MaterialsConfig,
        fantasy: f64,
        seed: WorldSeed,
        resolver: &dyn Resolver,
        wonders: Option<Arc<Wonders>>,
        sea_level: i32,
    ) -> soulgen_core::Result<Option<Self>> {
        let wonders = wonders.filter(|_| config.wonders).and_then(|w| {
            let paints: Vec<(u16, Paint)> = (0..)
                .map_while(|i| w.kind(i).map(|k| (i, k.name())))
                .filter_map(|(i, name)| {
                    PAINTS
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|&(_, p)| (i, p))
                })
                .collect();
            (!paints.is_empty()).then_some((w, paints))
        });
        let basalt_share = (config.basalt_coasts * fantasy).min(1.0);
        let threshold = |share: f64| {
            if share > 0.0 {
                patches::threshold(share)
            } else {
                f64::INFINITY
            }
        };
        let (strata, glaciers, basalt) = (
            threshold(config.vivid_strata),
            threshold(config.glaciers),
            threshold(basalt_share),
        );
        if wonders.is_none() && strata > 1.0 && glaciers > 1.0 && basalt > 1.0 {
            return Ok(None);
        }
        let part = |name: &str| seed.derive(&format!("surface.materials.{name}"));
        Ok(Some(Self {
            blocks: Blocks::new(resolver)?,
            config,
            sea_level,
            wonders,
            seeds: Seeds {
                strata: [part("strata"), part("strata.detail"), part("strata.bands")],
                glacier: [
                    part("glacier"),
                    part("glacier.detail"),
                    part("glacier.end"),
                    part("glacier.crevasses"),
                    part("glacier.blue"),
                ],
                basalt: [
                    part("basalt"),
                    part("basalt.detail"),
                    part("basalt.cells"),
                    part("basalt.stones"),
                ],
            },
            strata,
            glaciers,
            basalt,
        }))
    }

    /// What the wonder surfaces need to know around the chunk at `pos` with the lattice fields
    /// `lattice` of `model`: the painted wonders whose footprints reach into it and, where a
    /// glacier may lie in it, its valleys.
    pub(super) fn near(
        &self,
        pos: ChunkPos,
        lattice: &[[f32; LATTICE_FIELDS]; SIDE * SIDE],
        model: &dyn WorldModel,
    ) -> Near {
        let mut near = Near {
            valley: self.valleys(pos, lattice, model),
            ..Near::default()
        };
        let Some((wonders, paints)) = &self.wonders else {
            return near;
        };
        let (x0, z0) = (pos.x * 16, pos.z * 16);
        FOUND.with_borrow_mut(|found| {
            found.clear();
            wonders.around([x0, z0, x0 + 15, z0 + 15], found);
            let painted = found.iter().filter_map(|w| {
                let (_, paint) = paints.iter().find(|(i, _)| *i == w.kind)?;
                Some((*w, *paint))
            });
            for (slot, w) in near.list.iter_mut().zip(painted) {
                *slot = Some(w);
            }
        });
        near
    }

    /// Paints a dry column: a wonder's ground, a glacier or basalt columns; whether it did, so
    /// the hook's other ground stays off it. Sculptures high over the ground (floating islands,
    /// arches) keep theirs.
    pub(super) fn ground(&self, chunk: &mut ChunkData<'_>, c: &Column, near: &Near) -> bool {
        if crate::as_f32(c.top) > c.fields[HEIGHT] + SCULPTED_BLOCKS {
            return false;
        }
        if self.wonder(chunk, c, near, None) {
            return true;
        }
        if !chunk
            .get(c.lx, c.top, c.lz)
            .is_some_and(|b| self.blocks.covers(b))
        {
            return false;
        }
        let g = self.glacier(c, c.top, near);
        if g > 0.0 && c.slope <= GLACIER_SLOPE && self.dither(c, 0x61ac) < f64::from(g) * 4.0 {
            self.dry_glacier(chunk, c, g);
            return true;
        }
        let b = self.basalt_coast(c);
        if b > 0.0 && self.dither(c, 0xba5a) < b * 3.0 {
            self.dry_basalt(chunk, c, b);
            return true;
        }
        false
    }

    /// Paints a column under water at `water` (the Y of its surface): a wonder's bed, a frozen
    /// stream or basalt stepping stones; whether it did, so it gets no other bed.
    pub(super) fn under_water(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        water: i32,
        near: &Near,
    ) -> bool {
        if self.wonder(chunk, c, near, Some(water)) {
            return true;
        }
        let g = self.glacier(c, water, near);
        if g > 0.0 {
            let ice = self.ice(c, g);
            for y in c.top + 1..=water {
                chunk.set(c.lx, y, c.lz, ice);
            }
            self.bulge(chunk, c, water, g);
            return true;
        }
        let b = if water < self.sea_level && water - c.top <= BASALT_DEPTH {
            self.basalt_coast(c)
        } else {
            0.0
        };
        if b <= 0.0 {
            return false;
        }
        self.cover(chunk, c, c.top, 2, |_| self.blocks.basalt);
        if let Some(target) = self.stepping_stone(c.x, c.z, water, b) {
            let h = self.cell(c);
            for y in c.top + 1..=target {
                let here = chunk.get(c.lx, y, c.lz);
                if here == Some(self.blocks.water) || here == Some(self.blocks.air) {
                    chunk.set(c.lx, y, c.lz, self.column_top(h, y == target));
                }
            }
        }
        true
    }

    /// How the bare rock of a steep column with climate `rock` is layered, `None` for its
    /// climate's plain layers.
    pub(super) fn strata(&self, c: &Column, rock: Rock, near: &Near) -> Option<Strata> {
        let t = c.fields[TEMPERATURE];
        let stacks = near.iter().any(|(w, p)| {
            matches!(p, Paint::Stacks)
                && t < BASALT_WARM
                && w.seed & 1 == 0
                && distance(w, c) <= f64::from(w.radius) * (1.0 - EDGE_SWING * outline(w, c))
        });
        if stacks {
            return Some(Strata::Columns);
        }
        if self.strata > 1.0 {
            return None;
        }
        let [broad, detail, _] = self.seeds.strata;
        let n = Self::region(&[broad, detail], c.x, c.z, STRATA_BLOCKS)
            - STRATA_RUGGED * f64::from(c.fields[EROSION]);
        (n > self.strata).then_some(Strata::Vivid(rock))
    }

    /// The rock of `strata` at height `y` of column `c`, its layers moved up by `tilt` blocks.
    pub(super) fn layer(&self, strata: Strata, c: &Column, y: i32, tilt: f64) -> BlockId {
        let rock = match strata {
            Strata::Columns => return self.column_top(self.cell(c), false),
            Strata::Vivid(rock) => rock,
        };
        let layers = match rock {
            Rock::Hot => &self.blocks.hot,
            Rock::Temperate => &self.blocks.temperate,
            Rock::Cold => &self.blocks.cold,
        };
        // Strata join with the ones below into bands of one to four.
        let seed = self.seeds.strata[2];
        let s = floor((f64::from(y) + tilt) / STRATUM_BLOCKS);
        let base = (0..3)
            .find(|&k| mix64(seed ^ lattice(s - k, PRIME_Y)) & 1 == 1)
            .map_or(s - 3, |k| s - k);
        let mut pick = mix64(seed.rotate_left(17) ^ lattice(base, PRIME_Y)) % 100;
        for &(block, share) in layers {
            if pick < share {
                return block;
            }
            pick -= share;
        }
        self.blocks.basalt
    }

    /// Paints the wonder whose ground column `c` lies on, if any; whether it did. `water` is
    /// the Y of the water's surface over a column under water.
    fn wonder(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        near: &Near,
        water: Option<i32>,
    ) -> bool {
        for (w, paint) in near.iter() {
            let d = distance(w, c);
            let half = f64::from(w.size) * 0.5;
            let rr = d / half.max(1.0);
            let painted = match *paint {
                Paint::Volcano { crater, foot } if rr < foot => {
                    let (ux, uz) = (
                        f64::from(c.x - w.x) / d.max(1.0),
                        f64::from(c.z - w.z) / d.max(1.0),
                    );
                    let flow = gradient2(w.seed, ux * FLOW_RING + rr * FLOW_BEND, uz * FLOW_RING);
                    // A ragged crater: lobed, its edge dithered.
                    let lobed = 1.0 + EDGE_SWING * (1.0 - 2.0 * outline(w, c));
                    let dither = 0.04 * (hash::unit(hash::at2(w.seed ^ 0xc4a7, c.x, c.z)) - 0.5);
                    let cone = Cone {
                        rr,
                        crater: crater * lobed + dither,
                        foot,
                        flow,
                    };
                    self.volcano(chunk, c, w.seed, &cone, water.is_some())
                }
                Paint::Sinter => {
                    let rr = rr / (1.0 - EDGE_SWING * outline(w, c));
                    rr < 1.0 && self.sinter(chunk, c, w, rr, water.is_some())
                }
                _ => false,
            };
            if painted {
                return true;
            }
        }
        false
    }

    /// Volcanic rock on column `c` at its place `cone` on a volcano drawn from `seed`: a
    /// blackstone crater with an obsidian crust at lava, basalt flows down tuff slopes that fade
    /// into the land at the foot; whether it painted it.
    fn volcano(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        seed: u64,
        cone: &Cone,
        wet: bool,
    ) -> bool {
        let &Cone {
            rr,
            crater,
            foot,
            flow,
        } = cone;
        let b = &self.blocks;
        let h = hash::unit(hash::at2(seed, c.x, c.z));
        let rim = crater + 0.1;
        let material = if rr < crater {
            if !wet && self.at_lava(chunk, c) {
                b.obsidian
            } else if h < 0.25 {
                b.basalt
            } else {
                b.blackstone
            }
        } else if rr < rim {
            [b.blackstone, b.basalt, b.tuff][usize::from(h > 0.4) + usize::from(h > 0.75)]
        } else {
            let reach = foot - 0.12 * (1.0 - flow);
            let ash = (foot - rr) / (0.35 * foot);
            if flow > FLOW.0 && rr < reach {
                if flow > FLOW.1 && h < MAGMA && rr < f64::midpoint(rim, foot) {
                    b.magma
                } else if flow > FLOW.1 {
                    b.smooth_basalt
                } else {
                    b.basalt
                }
            } else if h < ash {
                b.tuff
            } else {
                return false;
            }
        };
        self.cover(chunk, c, c.top, WONDER_DEPTH, |depth| {
            if depth > 0 && material == b.magma {
                b.basalt
            } else {
                material
            }
        });
        true
    }

    /// Calcite sinter on a column `rr` halves of its size from the centre of hot springs `w`,
    /// fading at their edge: rims around the pools, beds of calcite and dripstone; whether it
    /// painted it.
    fn sinter(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        w: &Wonder,
        rr: f64,
        wet: bool,
    ) -> bool {
        let b = &self.blocks;
        let h = hash::unit(hash::at2(w.seed, c.x, c.z));
        if rr > 0.7 && h < (rr - 0.7) / 0.3 {
            return false;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let n = gradient2(w.seed, x / SINTER_BLOCKS, z / SINTER_BLOCKS);
        let rimmed = !wet && c.top <= c.shore + 1;
        let material = if rimmed || n < 0.4 {
            if !wet && rr > 0.8 && n < -0.45 {
                b.tuff
            } else {
                b.calcite
            }
        } else {
            b.dripstone
        };
        self.cover(chunk, c, c.top, 2, |_| material);
        true
    }

    /// Whether lava lies beside or right above the top of column `c`.
    fn at_lava(&self, chunk: &ChunkData<'_>, c: &Column) -> bool {
        let lava = Some(self.blocks.lava);
        chunk.get(c.lx, c.top + 1, c.lz) == lava
            || [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dz)| {
                let (Ok(x), Ok(z)) = (
                    usize::try_from(to_i32(c.lx) + dx),
                    usize::try_from(to_i32(c.lz) + dz),
                ) else {
                    return false;
                };
                x < 16 && z < 16 && chunk.get(x, c.top, z) == lava
            })
    }

    /// How many blocks lower than the ground around them the corners of the chunk at `pos`
    /// lie, if a glacier may lie in it: cold and high enough somewhere on its lattice and in
    /// a region with glaciers.
    fn valleys(
        &self,
        pos: ChunkPos,
        lattice: &[[f32; LATTICE_FIELDS]; SIDE * SIDE],
        model: &dyn WorldModel,
    ) -> Option<[f32; 4]> {
        if self.glaciers > 1.0 {
            return None;
        }
        let lowest = crate::as_f32(self.sea_level + self.config.glacier_end_blocks);
        let alpine = crate::as_f32(self.sea_level + ALPINE_BLOCKS + GLACIER_ALPINE_BLOCKS);
        let cold = lattice.iter().any(|p| {
            let t = p[TEMPERATURE];
            p[HEIGHT] >= lowest && (t < GLACIER_COLD || p[HEIGHT] >= alpine && t < GLACIER_WARM)
        });
        let (x0, z0) = (pos.x * 16, pos.z * 16);
        let [broad, detail, ..] = self.seeds.glacier;
        if !cold
            || Self::region(&[broad, detail], x0 + 8, z0 + 8, GLACIER_BLOCKS)
                <= self.glaciers - GLACIER_MARGIN
        {
            return None;
        }
        let r = VALLEY_RING_BLOCKS;
        let d = r * 7 / 10;
        let ring = [
            (0, 0),
            (r, 0),
            (-r, 0),
            (0, r),
            (0, -r),
            (d, d),
            (-d, -d),
            (d, -d),
            (-d, d),
        ];
        let mut positions = [[0; 2]; 36];
        for (k, p) in positions.iter_mut().enumerate() {
            let (corner, (dx, dz)) = (k / 9, ring[k % 9]);
            let (cx, cz) = (x0 + 16 * to_i32(corner % 2), z0 + 16 * to_i32(corner / 2));
            *p = [cx + dx, cz + dz];
        }
        let mut samples = [ColumnSample::default(); 36];
        model.sample(&positions, FieldSet::of(&[Field::Height]), &mut samples);
        let mut valley = [0.0; 4];
        for (v, s) in valley.iter_mut().zip(samples.as_chunks::<9>().0) {
            let h = |i: usize| s.get(i).map_or(0.0, |s| s.height);
            *v = [(1, 2), (3, 4), (5, 6), (7, 8)]
                .iter()
                .map(|&(a, b)| f32::midpoint(h(a), h(b)) - h(0))
                .fold(f32::MIN, f32::max);
        }
        Some(valley)
    }

    /// How much column `c` (with its surface at `surface`) lies in a glacier tongue, `0..=1`:
    /// in the valleys of cold mountains in the regions with glaciers, thinning to a snout
    /// where it melts.
    fn glacier(&self, c: &Column, surface: i32, near: &Near) -> f32 {
        let Some([a, b, cc, d]) = near.valley else {
            return 0.0;
        };
        let (fx, fz) = (
            crate::as_f32(to_i32(c.lx)) / 16.0,
            crate::as_f32(to_i32(c.lz)) / 16.0,
        );
        let valley = (a * (1.0 - fx) + b * fx) * (1.0 - fz) + (cc * (1.0 - fx) + d * fx) * fz;
        let deep = ((valley - VALLEY_DEPTH.0) / (VALLEY_DEPTH.1 - VALLEY_DEPTH.0)).clamp(0.0, 1.0);
        let (t, above) = (c.fields[TEMPERATURE], surface - self.sea_level);
        if deep <= 0.0
            || t >= GLACIER_WARM
            || t >= GLACIER_COLD && above < ALPINE_BLOCKS + GLACIER_ALPINE_BLOCKS
        {
            return 0.0;
        }
        let [broad, detail, end, ..] = self.seeds.glacier;
        let n = Self::region(&[broad, detail], c.x, c.z, GLACIER_BLOCKS);
        if n <= self.glaciers {
            return 0.0;
        }
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let (variation, scale) = GLACIER_END_VARIATION;
        let end = f64::from(self.config.glacier_end_blocks)
            + variation * (0.5 + 0.5 * gradient2(end, x / scale, z / scale))
            + if t < COLD { 0.0 } else { GLACIER_MILD_BLOCKS };
        let snout = ((f64::from(above) - end) / SNOUT_BLOCKS).clamp(0.0, 1.0);
        let edge = ((n - self.glaciers) / EDGE).clamp(0.0, 1.0);
        deep * crate::to_f32(snout.min(edge))
    }

    /// The ice of a glacier `g` thick at column `c`: blue ice in patches of its core, packed
    /// ice elsewhere.
    fn ice(&self, c: &Column, g: f32) -> BlockId {
        let blue = self.seeds.glacier[4];
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        if g > 0.8 && gradient2(blue, x / BLUE_ICE_BLOCKS, z / BLUE_ICE_BLOCKS) > 0.25 {
            self.blocks.blue_ice
        } else {
            self.blocks.packed_ice
        }
    }

    /// A glacier `g` thick over dry column `c`: ice for its ground, snow at its margin, the
    /// ice bulging above the ground but for its crevasses.
    fn dry_glacier(&self, chunk: &mut ChunkData<'_>, c: &Column, g: f32) {
        let top = if g < 0.3 {
            self.blocks.snow_block
        } else {
            self.ice(c, g)
        };
        self.cover(chunk, c, c.top, 2, |_| top);
        self.bulge(chunk, c, c.top, g);
    }

    /// The ice of a glacier `g` thick bulging over `surface` at column `c`, open at its
    /// crevasses.
    fn bulge(&self, chunk: &mut ChunkData<'_>, c: &Column, surface: i32, g: f32) {
        let (x, z) = (f64::from(c.x), f64::from(c.z));
        let crevasses = self.seeds.glacier[3];
        if g > 0.5 && gradient2(crevasses, x / CREVASSES.0, z / CREVASSES.0).abs() < CREVASSES.1 {
            return;
        }
        let height = floor(BULGE_BLOCKS * f64::from(g) + 0.5);
        let ice = self.ice(c, g);
        for y in surface + 1..=surface + height {
            if chunk.get(c.lx, y, c.lz) != Some(self.blocks.air) {
                break;
            }
            chunk.set(c.lx, y, c.lz, ice);
        }
    }

    /// How much dry column `c` lies on a basalt coast, `0..=1`: fading inland.
    fn basalt_coast(&self, c: &Column) -> f64 {
        if self.basalt > 1.0 || c.top - self.sea_level > BASALT_HEIGHT {
            return 0.0;
        }
        let inland = coast_blocks(f64::from(c.fields[CONTINENTALNESS]));
        if inland > BASALT_REACH {
            return 0.0;
        }
        self.basalt_coast_stretch(c)
            .min(1.0 - inland / BASALT_REACH)
    }

    /// How much column `c` lies in a stretch of basalt coast, `0..=1`, fading at its ends.
    fn basalt_coast_stretch(&self, c: &Column) -> f64 {
        if self.basalt > 1.0 || c.fields[TEMPERATURE] >= BASALT_WARM {
            return 0.0;
        }
        let [broad, detail, ..] = self.seeds.basalt;
        let n = Self::region(&[broad, detail], c.x, c.z, BASALT_BLOCKS);
        ((n - self.basalt) / EDGE).clamp(0.0, 1.0)
    }

    /// Basalt columns on dry column `c`, `b` into a basalt coast: each hexagonal column its own
    /// height near the sea, tuff and moss where they fade inland.
    fn dry_basalt(&self, chunk: &mut ChunkData<'_>, c: &Column, b: f64) {
        let h = self.cell(c);
        let blocks = &self.blocks;
        if b < 0.35 {
            let fringe = if h & 0x100 == 0 {
                blocks.moss
            } else {
                blocks.tuff
            };
            self.cover(chunk, c, c.top, 1, |_| fringe);
            return;
        }
        let rise = if b > 0.6 {
            i32::try_from(h % 3).unwrap_or(0)
        } else {
            0
        };
        self.cover(chunk, c, c.top, WONDER_DEPTH, |d| {
            self.column_top(h, d == 0 && rise == 0)
        });
        for y in c.top + 1..=c.top + rise {
            if chunk.get(c.lx, y, c.lz) != Some(blocks.air) {
                break;
            }
            chunk.set(c.lx, y, c.lz, self.column_top(h, y == c.top + rise));
        }
    }

    /// The top of the basalt stepping stone at block `(x, z)` in shallow water up to `water`,
    /// `b` into a basalt coast; `None` where the water stays open. The stones gather
    /// in clusters with warped, ragged outlines that thin out where the coast fades: just under
    /// or flush with the water at their edges, each hexagonal column its own height, the cores
    /// standing up to [`STONE_HEIGHT`] blocks out of the water.
    fn stepping_stone(&self, x: i32, z: i32, water: i32, b: f64) -> Option<i32> {
        let [_, _, cells, stones] = self.seeds.basalt;
        let (x0, z0) = (f64::from(x) / STONE_BLOCKS, f64::from(z) / STONE_BLOCKS);
        let warp = STONE_WARP / STONE_BLOCKS;
        let (x0, z0) = (
            x0 + warp * gradient2(mix64(stones ^ 1), x0 * 2.0, z0 * 2.0),
            z0 + warp * gradient2(mix64(stones ^ 2), x0 * 2.0, z0 * 2.0),
        );
        let cluster = patches::BROAD * gradient2(stones, x0, z0)
            + (1.0 - patches::BROAD)
                * gradient2(mix64(stones), x0 * patches::DETAIL, z0 * patches::DETAIL);
        let (q, r) = hex(x, z);
        let jitter = hash::unit(mix64(hash::at2(cells, q, r))) - 0.5;
        let threshold = STONE_THRESHOLD.1 + (STONE_THRESHOLD.0 - STONE_THRESHOLD.1) * b;
        let above = cluster + jitter * STONE_JITTER - threshold;
        (above > 0.0).then(|| water + floor(above * STONE_RISE).min(STONE_HEIGHT + 1) - 1)
    }

    /// The block of a basalt column with hash `h`: smooth basalt on top of some.
    fn column_top(&self, h: u64, top: bool) -> BlockId {
        if top && h & 0x30 == 0 {
            self.blocks.smooth_basalt
        } else {
            self.blocks.basalt
        }
    }

    /// The hash of the hexagonal basalt column holding column `c`.
    fn cell(&self, c: &Column) -> u64 {
        let (q, r) = hex(c.x, c.z);
        hash::at2(self.seeds.basalt[2], q, r)
    }

    /// A random value of column `c` for `salt`, `0..1`.
    fn dither(&self, c: &Column, salt: u64) -> f64 {
        hash::unit(hash::at2(self.seeds.strata[0] ^ salt, c.x, c.z))
    }

    /// The two-octave region noise of `seeds` at block `(x, z)` with regions `scale` blocks across,
    /// as the patches draw it (so [`patches::threshold`] holds).
    fn region(seeds: &[u64; 2], x: i32, z: i32, scale: f64) -> f64 {
        let (x, z) = (f64::from(x) / scale, f64::from(z) / scale);
        patches::BROAD * gradient2(seeds[0], x, z)
            + (1.0 - patches::BROAD) * gradient2(seeds[1], x * patches::DETAIL, z * patches::DETAIL)
    }

    /// Replaces up to `depth` blocks down from `top` with `material(depth)` where they are
    /// ground the wonder surfaces may cover.
    fn cover(
        &self,
        chunk: &mut ChunkData<'_>,
        c: &Column,
        top: i32,
        depth: i32,
        material: impl Fn(i32) -> BlockId,
    ) {
        for d in 0..depth {
            let y = top - d;
            match chunk.get(c.lx, y, c.lz) {
                Some(block) if self.blocks.covers(block) => chunk.set(c.lx, y, c.lz, material(d)),
                _ => break,
            }
        }
    }
}

/// Blocks from the centre of wonder `w` to column `c`.
fn distance(w: &Wonder, c: &Column) -> f64 {
    f64::from(c.x - w.x).hypot(f64::from(c.z - w.z))
}

/// The random lobes of wonder `w`'s painted outline towards column `c`, `0..=1`.
fn outline(w: &Wonder, c: &Column) -> f64 {
    let lobes = Lobes::new(w.seed ^ 0x0071_17e5, 2, 5);
    0.5 + 0.5 * lobes.towards(f64::from(c.x - w.x), f64::from(c.z - w.z))
}

/// The axial coordinates of the cell of a hexagonal grid ([`HEX_BLOCKS`] across its flats)
/// holding block `(x, z)`.
fn hex(x: i32, z: i32) -> (i32, i32) {
    let size = HEX_BLOCKS / 3.0_f64.sqrt();
    let (x, z) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
    let q = (3.0_f64.sqrt() / 3.0 * x - z / 3.0) / size;
    let r = (2.0 / 3.0 * z) / size;
    let s = -q - r;
    let round = |v: f64| floor(v + 0.5);
    let (mut rq, mut rr, rs) = (round(q), round(r), round(s));
    let (dq, dr, ds) = (
        (f64::from(rq) - q).abs(),
        (f64::from(rr) - r).abs(),
        (f64::from(rs) - s).abs(),
    );
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    (rq, rr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_cells_are_about_three_blocks_across() {
        let mut cells = Vec::new();
        for z in 0..30 {
            for x in 0..30 {
                cells.push(hex(x, z));
            }
        }
        cells.sort_unstable();
        cells.dedup();
        // 900 blocks over cells of about 7.8 blocks (a hexagon 3 across its flats).
        assert!((100..130).contains(&cells.len()), "{}", cells.len());
    }

    #[test]
    fn stepping_stones_vary_in_height_and_leave_open_water() {
        let names = soulgen_core::headless::Names::default();
        let materials = Materials::new(
            MaterialsConfig::default(),
            1.0,
            WorldSeed::new(7),
            &names,
            None,
            63,
        )
        .unwrap()
        .unwrap();
        // Tops at the heart of a basalt coast in water up to 62: open water, a block under the
        // water, flush, 1, 2 and 3 blocks above it.
        let mut tops = [0_u32; 6];
        for z in 0..256 {
            for x in 0..256 {
                let top = materials
                    .stepping_stone(x, z, 62, 1.0)
                    .map_or(-2, |t| t - 62);
                tops[usize::try_from(top + 2).unwrap()] += 1;
            }
        }
        let stones: u32 = tops[1..].iter().sum();
        assert!(
            (0.2..0.6).contains(&(f64::from(stones) / 65536.0)),
            "{tops:?}"
        );
        assert!(tops[1..].iter().all(|&n| n > 0), "{tops:?}");
        assert!(tops[1..].iter().all(|&n| n * 2 < stones), "{tops:?}");
        // A few stand tall.
        assert!(tops[5] * 8 < stones, "{tops:?}");
    }
}
