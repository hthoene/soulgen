//! Structure sites: building ground for Vanilla's surface structures (villages, pillager
//! outposts, woodland mansions, desert pyramids, jungle temples, igloos, swamp huts,
//! abandoned camps).
//!
//! The built-in generator places these structures itself, on SoulGen's terrain. Where they may
//! start is a pure function of the world seed: each structure set's `random_spread` placement
//! picks one candidate chunk per region of `spacing` chunks. This module computes the same
//! candidates and shapes a site around each: the ground inside its radius is pulled towards
//! the site's mean height, then blends back into the land over a ring. Villages then sit on
//! level ground instead of across cliffs, gorges or steep slopes, and temples neither float nor
//! sink into a hillside. The built-in beard still fits each piece to the last block.
//!
//! A site is skipped where the land is too rugged ([`SitesConfig::max_relief_blocks`]:
//! mountains stay mountains) or where it lies in the sea or on the coast (the structure would
//! not start in an ocean, beach or stony shore). A flooded site whose climate is land's (a basin below sea level, a lake) is raised
//! out of the water instead: Vanilla starts the structure by its biome and would set it on the
//! water ([`Sites::dry`]). Whether the biome lets the structure start is Vanilla's decision; a
//! site without a structure is just a level patch of land.
//!
//! Not here: the structures themselves, underground and ocean structures (they follow the
//! built-in terrain and need no site). The drainage routes rivers around sites through
//! [`Sites::weight`].

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use soulgen_config::{Options, Problems, Section};
use soulgen_core::cache::Cache;
use soulgen_core::role::WaterSample;
use soulgen_core::seed::WorldSeed;
use soulgen_noise::gradient2;
use soulgen_noise::hash::{at2, derive};
use soulgen_noise::outline::Lobes;

/// Site values cached: a few generation fronts' or the rows a continent's drainage plan
/// sweeps at a time (its nodes visit the sites row by row, about a thousand regions apart
/// from each other on a large continent; fewer made it compute each site three times). Each
/// entry holds one `Option<Pad>` (about 32 bytes) besides the cache's own 100: about 1 MiB.
const CACHE_CAPACITY: usize = 8192;

/// The most sites that reach one chunk (several per kind where regions meet).
const MAX_NEAR: usize = 32;

/// `cos(45°)`.
const D: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Directions of the samples on a ring around a site's centre.
const RING: [(f32, f32); 8] = [
    (1.0, 0.0),
    (D, D),
    (0.0, 1.0),
    (-D, D),
    (-1.0, 0.0),
    (-D, -D),
    (0.0, -1.0),
    (D, -D),
];

/// Size of the wobble of a site's edge, in blocks: sites are not drawn with a compass.
const WOBBLE_SIZE_BLOCKS: f64 = 40.0;
/// How far a site's level ground bulges beyond its radius in lobes, as a share of it: never
/// less than the radius, so structures keep their ground.
const PAD_LOBES: f32 = 0.3;

/// Continentalness below which the biome table chooses oceans and, up to here, the coast's
/// beaches and stony shores: no structure with a site starts there, so its site would only
/// raise and level a patch of the shore.
const COAST_CONTINENTALNESS: f32 = -0.11;

/// Blocks above the water a site that needs dry land is raised to.
const DRY_BLOCKS: f32 = 2.0;

/// Share of a site's edge profile from which its ground stands fully out of the water: the
/// shore lies in the outer part of the blend ring.
const DRY_EDGE: f32 = 0.3;

/// How far the shore of a raised site wanders, as a share of [`DRY_EDGE`], and the sizes of
/// its lobes and of its bays and points in blocks: a raised site is no round island.
const SHORE_WANDER: (f32, [f64; 2]) = (0.85, [48.0, 14.0]);

/// How the frequency of a structure set's candidates is reduced (`frequency_reduction_method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrequencyReduction {
    /// `default`: a float from the candidate's salted seed.
    Default,
    /// `legacy_type_1`: pillager outposts' reducer.
    #[serde(rename = "legacy_type_1")]
    LegacyType1,
}

impl Options for FrequencyReduction {}

soulgen_config::options! {
    /// The sites of one structure set. Placement values are those of the set's
    /// `random_spread` placement in the data pack; change them only together with it.
    pub struct SiteOptions {
        /// Whether sites are shaped for this structure set.
        pub enabled: bool = true;
        /// The set's `spacing`: one candidate per square of this many chunks.
        pub spacing_chunks: i32 = 32, 2..=4096;
        /// The set's `separation`: candidates keep this many chunks from the square's far edges.
        pub separation_chunks: i32 = 8, 0..=4095;
        /// The set's `salt`.
        pub salt: i32 = 0;
        /// Whether the set's `spread_type` is `triangular` (candidates gather in the middle).
        pub triangular: bool = false;
        /// The set's `frequency`: share of candidates that may hold a start.
        pub frequency: f64 = 1.0, 0.0..=1.0;
        /// The set's `frequency_reduction_method` (`default` or `legacy_type_1`).
        pub frequency_reduction: FrequencyReduction = FrequencyReduction::Default;
        /// Radius of the level ground around the start, in blocks.
        pub radius_blocks: f64 = 16.0, 0.0..=128.0;
        /// Width of the ring over which the level ground blends back into the land, in blocks.
        pub blend_blocks: f64 = 24.0, 4.0..=128.0;
        /// Whether the structure needs dry land: a site in a lake or in a basin below sea
        /// level is raised out of the water instead of left alone (swamp huts stand in it).
        pub dry_land: bool = true;
    }
}

impl SiteOptions {
    /// Options of a set with `spacing`, `separation` and `salt` and a site of `radius` and
    /// `blend` blocks.
    fn set(spacing: i32, separation: i32, salt: i32, radius: f64, blend: f64) -> Self {
        Self {
            spacing_chunks: spacing,
            separation_chunks: separation,
            salt,
            radius_blocks: radius,
            blend_blocks: blend,
            ..Self::default()
        }
    }
}

soulgen_config::options! {
    /// Structure sites: level building ground where Vanilla's surface structures may start
    /// (villages, outposts, mansions, temples, igloos, swamp huts, camps), blended into the
    /// land.
    pub struct SitesConfig {
        /// Whether sites are shaped at all; without them structures sit on the bare terrain
        /// as in Vanilla.
        pub enabled: bool = true;
        /// How level a site's ground becomes: 0 leaves it as it is, 1 makes it flat; 0.9
        /// keeps a gentle tenth of the land's ups and downs.
        pub flatness: f64 = 0.9, 0.0..=1.0;
        /// Height difference within a site, in blocks, up to which it is levelled fully;
        /// above it levelling fades out and stops at twice this, so mountains stay rugged.
        pub max_relief_blocks: f64 = 48.0, 1.0..=256.0;
        /// Villages (`minecraft:villages`): a town of up to about 80 blocks around its centre.
        pub villages: SiteOptions = SiteOptions::set(34, 8, 10_387_312, 48.0, 40.0);
        /// Pillager outposts (`minecraft:pillager_outposts`): a tower with its camp.
        pub pillager_outposts: SiteOptions = SiteOptions {
            frequency: 0.2,
            frequency_reduction: FrequencyReduction::LegacyType1,
            ..SiteOptions::set(32, 8, 165_745_296, 24.0, 32.0)
        };
        /// Woodland mansions (`minecraft:woodland_mansions`).
        pub woodland_mansions: SiteOptions = SiteOptions {
            triangular: true,
            ..SiteOptions::set(80, 20, 10_387_319, 40.0, 48.0)
        };
        /// Desert pyramids (`minecraft:desert_pyramids`).
        pub desert_pyramids: SiteOptions = SiteOptions::set(32, 8, 14_357_617, 20.0, 24.0);
        /// Jungle temples (`minecraft:jungle_temples`).
        pub jungle_temples: SiteOptions = SiteOptions::set(32, 8, 14_357_619, 16.0, 24.0);
        /// Igloos (`minecraft:igloos`).
        pub igloos: SiteOptions = SiteOptions::set(32, 8, 14_357_618, 10.0, 16.0);
        /// Swamp huts (`minecraft:swamp_huts`): they stand on stilts in the water.
        pub swamp_huts: SiteOptions = SiteOptions {
            dry_land: false,
            ..SiteOptions::set(32, 8, 14_357_620, 10.0, 16.0)
        };
        /// Abandoned camps (`minecraft:abandoned_camp`): a tent with its campfire.
        pub abandoned_camps: SiteOptions = SiteOptions::set(37, 8, 91_231_127, 12.0, 20.0);
    }
}

impl SitesConfig {
    /// Every structure set's options with its name.
    fn kinds(&self) -> [(&'static str, &SiteOptions); 8] {
        [
            ("villages", &self.villages),
            ("pillager_outposts", &self.pillager_outposts),
            ("woodland_mansions", &self.woodland_mansions),
            ("desert_pyramids", &self.desert_pyramids),
            ("jungle_temples", &self.jungle_temples),
            ("igloos", &self.igloos),
            ("swamp_huts", &self.swamp_huts),
            ("abandoned_camps", &self.abandoned_camps),
        ]
    }
}

impl Section for SitesConfig {
    const NAME: &'static str = "sites";

    fn rules(&self, problems: &mut Problems) {
        for (name, kind) in self.kinds() {
            if kind.separation_chunks >= kind.spacing_chunks {
                problems.push(
                    &format!("{}.{name}.separation_chunks", Self::NAME),
                    "must be below spacing_chunks",
                );
            }
        }
    }
}

/// The level ground of one site.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pad {
    /// Block X of its centre.
    x: f32,
    /// Block Z of its centre.
    z: f32,
    /// The height its ground is pulled to.
    height: f32,
    /// Radius of the level ground, in blocks.
    radius: f32,
    /// Width of the blend ring, in blocks.
    blend: f32,
    /// Share of the way to `height` the core's ground moves, `0..=1`.
    strength: f32,
    /// Whether its ground is raised out of the water ([`SiteOptions::dry_land`]).
    dry: bool,
    /// Draws the lobes of its outline.
    seed: u64,
}

/// The sites that reach one chunk: found once per chunk, applied per column.
#[derive(Debug, Clone, Copy)]
pub struct Near {
    pads: [Pad; MAX_NEAR],
    len: usize,
}

impl Default for Near {
    fn default() -> Self {
        Self {
            pads: [Pad::default(); MAX_NEAR],
            len: 0,
        }
    }
}

impl Near {
    fn pads(&self) -> &[Pad] {
        self.pads.get(..self.len).unwrap_or(&[])
    }

    fn push(&mut self, pad: Pad) {
        if let Some(slot) = self.pads.get_mut(self.len) {
            *slot = pad;
            self.len += 1;
        }
    }
}

/// One structure set's placement and site size, ready for use.
#[derive(Debug, Clone, Copy)]
struct Kind {
    spacing: i32,
    limit: i32,
    salt: i32,
    triangular: bool,
    frequency: f32,
    reduction: FrequencyReduction,
    radius: f32,
    blend: f32,
    dry: bool,
}

/// The structure sites of a world: immutable apart from the shared cache of site heights.
#[derive(Debug)]
pub struct Sites {
    kinds: Vec<Kind>,
    /// Minecraft's world seed, as the structure placement uses it.
    seed: i64,
    wobble_seed: u64,
    shore_seed: u64,
    flatness: f32,
    max_relief: f32,
    sea_level: f32,
    /// Site of (kind, region x, region z), `None` where none is shaped.
    cache: Cache<(usize, i32, i32), Option<Pad>>,
    /// Tells this world's sites from another's in the thread's last chunk ([`LAST`]).
    id: u64,
}

/// Ids of the worlds' sites.
static IDS: AtomicU64 = AtomicU64::new(0);

/// The sites near one chunk of one world's sites: their id, the chunk, the sites.
type Last = Option<(u64, (i32, i32), Near)>;

thread_local! {
    /// The sites near the chunk asked for last on this thread: the model asks once per
    /// column, mostly for the same chunk in a row.
    static LAST: Cell<Last> = const { Cell::new(None) };
}

impl Sites {
    /// The sites of `config` in the world with `seed` and `sea_level`.
    pub fn new(config: &SitesConfig, seed: WorldSeed, sea_level: i32) -> Self {
        let kinds = config
            .kinds()
            .into_iter()
            .filter(|(_, k)| config.enabled && k.enabled && k.frequency > 0.0)
            .map(|(_, k)| Kind {
                spacing: k.spacing_chunks,
                limit: (k.spacing_chunks - k.separation_chunks).max(1),
                salt: k.salt,
                triangular: k.triangular,
                frequency: crate::to_f32(k.frequency),
                reduction: k.frequency_reduction,
                radius: crate::to_f32(k.radius_blocks),
                blend: crate::to_f32(k.blend_blocks),
                dry: k.dry_land,
            })
            .collect();
        Self {
            kinds,
            seed: seed.value(),
            wobble_seed: derive(seed.derive("sites"), "wobble"),
            shore_seed: derive(seed.derive("sites"), "shore"),
            flatness: crate::to_f32(config.flatness),
            max_relief: crate::to_f32(config.max_relief_blocks),
            sea_level: crate::as_f32(sea_level),
            cache: Cache::new(CACHE_CAPACITY),
            id: IDS.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// The sites that reach chunk (`cx`, `cz`); `ground` gives the land's height before sites
    /// and the climate's continentalness.
    pub fn near(&self, cx: i32, cz: i32, ground: &impl Fn(f64, f64) -> (f32, f32)) -> Near {
        if let Some((id, at, near)) = LAST.get()
            && id == self.id
            && at == (cx, cz)
        {
            return near;
        }
        let mut near = Near::default();
        for (index, kind) in self.kinds.iter().enumerate() {
            let reach = blocks_to_chunks(kind.radius * (1.0 + PAD_LOBES) + kind.blend);
            let regions = |c: i32| {
                (c - reach).div_euclid(kind.spacing)..=(c + reach).div_euclid(kind.spacing)
            };
            for rz in regions(cz) {
                for rx in regions(cx) {
                    let pad = self
                        .cache
                        .get_or_compute((index, rx, rz), || self.site(kind, rx, rz, ground));
                    if let Some(pad) = *pad {
                        near.push(pad);
                    }
                }
            }
        }
        LAST.set(Some((self.id, (cx, cz), near)));
        near
    }

    /// `ground` at block (`x`, `z`) shaped by the sites in `near`.
    pub fn shape(&self, x: i32, z: i32, ground: f32, near: &Near) -> f32 {
        near.pads().iter().fold(ground, |height, pad| {
            height + (pad.height - height) * self.pad_weight(pad, x, z)
        })
    }

    /// How strongly the sites in `near` level block (`x`, `z`), `0..=1`: rivers keep off
    /// where it is high.
    pub fn weight(&self, x: i32, z: i32, near: &Near) -> f32 {
        near.pads()
            .iter()
            .fold(0.0, |w: f32, pad| w.max(self.pad_weight(pad, x, z)))
    }

    /// `height` of block (`x`, `z`) raised out of `water` where a site in `near` needs dry
    /// land: fully over the site's core, fading out in its blend ring. River channels stay: a
    /// river a site could not route away still flows through.
    pub fn dry(&self, x: i32, z: i32, height: f32, water: &WaterSample, near: &Near) -> f32 {
        let target = water.level + DRY_BLOCKS;
        if height >= target {
            return height;
        }
        let profile = near
            .pads()
            .iter()
            .filter(|pad| pad.dry)
            .fold(0.0, |p: f32, pad| p.max(self.profile(pad, x, z)));
        if profile <= 0.0 {
            return height;
        }
        let [lobes, bays] = SHORE_WANDER
            .1
            .map(|size| gradient2(self.shore_seed, f64::from(x) / size, f64::from(z) / size));
        let wander = 0.6 * lobes + 0.4 * bays;
        let edge = DRY_EDGE * (1.0 + SHORE_WANDER.0 * crate::to_f32(wander));
        let lift = (profile / edge).min(1.0) * (1.0 - water.river.clamp(0.0, 1.0));
        height + (target - height) * lift
    }

    /// How strongly `pad` levels block (`x`, `z`), `0..=1`.
    fn pad_weight(&self, pad: &Pad, x: i32, z: i32) -> f32 {
        self.profile(pad, x, z) * pad.strength
    }

    /// The edge profile of `pad` at block (`x`, `z`): 1 in its core, falling to 0 across its
    /// blend ring.
    fn profile(&self, pad: &Pad, x: i32, z: i32) -> f32 {
        let (dx, dz) = (crate::as_f32(x) - pad.x, crate::as_f32(z) - pad.z);
        let most = pad.radius * (1.0 + PAD_LOBES) + pad.blend;
        let squared = dx * dx + dz * dz;
        if squared >= most * most {
            return 0.0;
        }
        let lobes = Lobes::new(pad.seed, 1, 3).towards(f64::from(dx), f64::from(dz));
        let reach = pad.radius * (1.0 + PAD_LOBES * crate::to_f32(0.5 + 0.5 * lobes)) + pad.blend;
        let wobble = gradient2(
            self.wobble_seed,
            f64::from(x) / WOBBLE_SIZE_BLOCKS,
            f64::from(z) / WOBBLE_SIZE_BLOCKS,
        );
        let distance = squared.sqrt() + crate::to_f32(wobble) * 0.3 * pad.blend;
        let t = ((reach - distance) / pad.blend).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The site of `kind` in region (`rx`, `rz`), if it is shaped.
    fn site(
        &self,
        kind: &Kind,
        rx: i32,
        rz: i32,
        ground: &impl Fn(f64, f64) -> (f32, f32),
    ) -> Option<Pad> {
        let (cx, cz) = self.candidate(kind, rx, rz)?;
        let (x, z) = (cx * 16 + 8, cz * 16 + 8);
        let (fx, fz) = (crate::as_f32(x), crate::as_f32(z));
        let mut heights = [0.0_f32; 1 + 2 * RING.len()];
        let (centre, continentalness) = ground(f64::from(x), f64::from(z));
        if let Some(first) = heights.first_mut() {
            *first = centre;
        }
        let rings = [kind.radius * 0.5, kind.radius.max(4.0)];
        let samples = rings
            .iter()
            .flat_map(|r| RING.iter().map(move |(ux, uz)| (ux * r, uz * r)));
        for ((dx, dz), h) in samples.zip(heights.iter_mut().skip(1)) {
            *h = ground(f64::from(fx + dx), f64::from(fz + dz)).0;
        }
        let wet = heights.iter().filter(|h| **h < self.sea_level).count();
        let flooded = centre < self.sea_level + 1.0 || wet * 3 > heights.len();
        if continentalness < COAST_CONTINENTALNESS || flooded && !kind.dry {
            return None;
        }
        let (min, max, sum) = heights
            .iter()
            .fold((f32::MAX, f32::MIN, 0.0), |(lo, hi, s), h| {
                (lo.min(*h), hi.max(*h), s + h)
            });
        let relief = max - min;
        let t = ((relief - self.max_relief) / self.max_relief).clamp(0.0, 1.0);
        let strength = self.flatness * (1.0 - t * t * (3.0 - 2.0 * t));
        #[expect(clippy::cast_precision_loss, reason = "17 samples")]
        let mean = sum / heights.len() as f32;
        (strength > 0.0).then_some(Pad {
            x: fx,
            z: fz,
            height: mean.max(self.sea_level + 2.0),
            radius: kind.radius,
            blend: kind.blend,
            strength,
            dry: kind.dry,
            seed: at2(self.wobble_seed, x, z),
        })
    }

    /// The candidate chunk of `kind` in region (`rx`, `rz`) if its frequency keeps it
    /// (`RandomSpreadStructurePlacement`).
    fn candidate(&self, kind: &Kind, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let spread = Spread {
            spacing: kind.spacing,
            limit: kind.limit,
            salt: kind.salt,
            triangular: kind.triangular,
        };
        let (cx, cz) = spread.candidate(self.seed, rx, rz);
        (kind.frequency >= 1.0 || self.kept(kind, cx, cz)).then_some((cx, cz))
    }

    /// Whether the frequency reduction keeps the candidate in chunk (`cx`, `cz`).
    fn kept(&self, kind: &Kind, cx: i32, cz: i32) -> bool {
        match kind.reduction {
            FrequencyReduction::Default => {
                let mut random = JavaRandom::large_feature(self.seed, cx, cz, kind.salt);
                random.next_float() < kind.frequency
            }
            FrequencyReduction::LegacyType1 => {
                let mut random =
                    JavaRandom::new(i64::from((cx >> 4) ^ ((cz >> 4) << 4)) ^ self.seed);
                random.next(32);
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "Java's (int) cast of a frequency in (0, 1]: at most 2^24"
                )]
                let bound = (1.0 / kind.frequency) as i32;
                random.next_bounded(bound.max(1)) == 0
            }
        }
    }
}

/// A structure set's `random_spread` placement, without its frequency.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spread {
    /// `spacing`, in chunks.
    pub(crate) spacing: i32,
    /// `spacing - separation`, at least 1.
    pub(crate) limit: i32,
    /// `salt`.
    pub(crate) salt: i32,
    /// Whether `spread_type` is `triangular`.
    pub(crate) triangular: bool,
}

impl Spread {
    /// The candidate chunk of region (`rx`, `rz`) in the world with Minecraft's `seed`
    /// (`RandomSpreadStructurePlacement.getPotentialStructureChunk`).
    pub(crate) fn candidate(&self, seed: i64, rx: i32, rz: i32) -> (i32, i32) {
        let mut random = JavaRandom::large_feature(seed, rx, rz, self.salt);
        let mut spread = || {
            if self.triangular {
                i32::midpoint(
                    random.next_bounded(self.limit),
                    random.next_bounded(self.limit),
                )
            } else {
                random.next_bounded(self.limit)
            }
        };
        let offset_x = spread();
        let offset_z = spread();
        (
            rx.wrapping_mul(self.spacing).wrapping_add(offset_x),
            rz.wrapping_mul(self.spacing).wrapping_add(offset_z),
        )
    }
}

/// Chunks that `blocks` reach, rounded up.
#[expect(
    clippy::cast_possible_truncation,
    reason = "site sizes are at most 256 blocks"
)]
fn blocks_to_chunks(blocks: f32) -> i32 {
    (blocks / 16.0).ceil() as i32 + 1
}

/// Java's `java.util.Random`, as Vanilla's structure placement and carvers draw from it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    const MULTIPLIER: i64 = 0x5_DEEC_E66D;
    const MASK: i64 = (1 << 48) - 1;

    pub(crate) fn new(seed: i64) -> Self {
        Self {
            seed: (seed ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// `WorldgenRandom.setLargeFeatureWithSalt`.
    fn large_feature(seed: i64, x: i32, z: i32, salt: i32) -> Self {
        Self::new(
            i64::from(x)
                .wrapping_mul(341_873_128_712)
                .wrapping_add(i64::from(z).wrapping_mul(132_897_987_541))
                .wrapping_add(seed)
                .wrapping_add(i64::from(salt)),
        )
    }

    /// `WorldgenRandom.setLargeFeatureSeed`.
    pub(crate) fn large_feature_of_chunk(seed: i64, cx: i32, cz: i32) -> Self {
        let mut random = Self::new(seed);
        let x = i64::from(cx).wrapping_mul(random.next_long());
        let z = i64::from(cz).wrapping_mul(random.next_long());
        Self::new(x ^ z ^ seed)
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "Java's (int) cast of at most 32 bits"
    )]
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB) & Self::MASK;
        (self.seed >> (48 - bits)) as i32
    }

    /// `nextInt(bound)` for `bound > 0`.
    pub(crate) fn next_bounded(&mut self, bound: i32) -> i32 {
        if bound.isolate_lowest_one() == bound {
            #[expect(clippy::cast_possible_truncation, reason = "below bound")]
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }

    /// `nextLong()`.
    pub(crate) fn next_long(&mut self) -> i64 {
        let high = i64::from(self.next(32));
        let low = i64::from(self.next(32));
        (high << 32).wrapping_add(low)
    }

    /// `nextDouble()`.
    pub(crate) fn next_double(&mut self) -> f64 {
        let high = i64::from(self.next(26));
        let low = i64::from(self.next(27));
        #[expect(clippy::cast_precision_loss, reason = "53 bits are exact in f64")]
        let bits = ((high << 27) + low) as f64;
        bits * f64::from(2.0_f32).powi(-53)
    }

    /// `nextFloat()`.
    pub(crate) fn next_float(&mut self) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "24 bits are exact in f32")]
        let bits = self.next(24) as f32;
        bits / 16_777_216.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(config: &SitesConfig) -> Sites {
        Sites::new(config, WorldSeed::new(-2_022_051_715), 63)
    }

    /// `java.util.Random` gives Java's numbers.
    #[test]
    fn java_random_matches_java() {
        let mut random = JavaRandom::new(42);
        assert_eq!(random.next(32), -1_170_105_035);
        let mut random = JavaRandom::new(42);
        assert!((random.next_float() - 0.727_563_7).abs() < 1e-6);
    }

    /// The candidates are where Vanilla started structures in a world of seed `soulgen`
    /// (Soulshale with SoulGen's terrain).
    #[test]
    fn candidates_match_vanilla() {
        let sites = sites(&SitesConfig::default());
        let starts = [
            (
                0,
                [(172_i32, -195_i32), (239, -261), (127, -191), (218, -253)],
            ),
            (1, [(232, -208); 4]),
            (4, [(169, -287), (145, -288), (169, -287), (145, -288)]),
            (7, [(228, -279), (176, -295), (172, -179), (228, -279)]),
        ];
        for (index, chunks) in starts {
            let kind = &sites.kinds[index];
            for (cx, cz) in chunks {
                let (rx, rz) = (cx.div_euclid(kind.spacing), cz.div_euclid(kind.spacing));
                assert_eq!(sites.candidate(kind, rx, rz), Some((cx, cz)), "{index}");
            }
        }
    }

    /// Candidates stay inside their region's square, away from its far edges.
    #[test]
    fn candidates_stay_in_their_region() {
        let sites = sites(&SitesConfig::default());
        for kind in &sites.kinds {
            for (rx, rz) in [(0, 0), (-3, 7), (12, -40)] {
                if let Some((cx, cz)) = sites.candidate(kind, rx, rz) {
                    let start = (rx * kind.spacing, rz * kind.spacing);
                    assert!((start.0..start.0 + kind.limit).contains(&cx));
                    assert!((start.1..start.1 + kind.limit).contains(&cz));
                }
            }
        }
    }

    /// A site levels gentle land, leaves mountains and the sea alone, and fades out at its
    /// edge; the same input gives the same output.
    #[test]
    fn sites_level_gentle_land_only() {
        let sites = sites(&SitesConfig::default());
        let hills = |x: f64, z: f64| (80.0 + crate::to_f32((x * 0.05).sin() * 8.0 + z * 0.02), 0.3);
        let kind = sites.kinds[0];
        let (rx, rz) = (3, 5);
        let pad = sites.site(&kind, rx, rz, &hills).unwrap();
        assert_eq!(sites.site(&kind, rx, rz, &hills), Some(pad));
        assert!((pad.strength - 0.9).abs() < 1e-6);
        let mut near = Near::default();
        near.push(pad);
        #[expect(clippy::cast_possible_truncation, reason = "test positions")]
        let (x, z) = (pad.x as i32, pad.z as i32);
        let at = |dx: i32| {
            let ground = hills(f64::from(x + dx), f64::from(z)).0;
            (ground, sites.shape(x + dx, z, ground, &near))
        };
        let (ground, shaped) = at(10);
        assert!((shaped - pad.height).abs() <= (ground - pad.height).abs() * 0.11 + 1e-3);
        let (ground, shaped) = at(200);
        assert_eq!(ground, shaped);
        assert!((sites.weight(x, z, &near) - pad.strength).abs() < 1e-6);
        assert_eq!(sites.weight(x + 200, z, &near), 0.0);
        let mountains =
            |x: f64, z: f64| (crate::to_f32((x * 0.1).sin() * 60.0 + z * 0.0) + 120.0, 0.3);
        assert_eq!(sites.site(&kind, rx, rz, &mountains), None);
        assert_eq!(sites.site(&kind, rx, rz, &|_, _| (40.0, -0.3)), None);
    }

    /// A flooded site on land (a basin below sea level, a lake) stands out of the water over
    /// its core and slopes back under it beyond its blend ring; swamp huts and rivers stay in
    /// the water.
    #[test]
    fn flooded_sites_on_land_stand_dry() {
        let sites = sites(&SitesConfig::default());
        let basin = |_: f64, _: f64| (56.0, 0.05);
        let pad = sites.site(&sites.kinds[0], 3, 5, &basin).unwrap();
        assert!(pad.height >= 65.0, "{pad:?}");
        assert_eq!(sites.site(&sites.kinds[6], 3, 5, &basin), None);
        let mut near = Near::default();
        near.push(pad);
        #[expect(clippy::cast_possible_truncation, reason = "test positions")]
        let (x, z) = (pad.x as i32, pad.z as i32);
        let height = |dx: i32, level: f32, river: f32| {
            let shaped = sites.shape(x + dx, z, 56.0, &near);
            let water = WaterSample {
                level,
                river,
                carve: 0.0,
            };
            sites.dry(x + dx, z, shaped, &water, &near)
        };
        for dx in (0..60).step_by(4) {
            assert!(height(dx, 63.0, 0.0) >= 64.0, "{dx}");
            assert!(height(-dx, 70.0, 0.0) >= 71.0, "{dx}");
        }
        assert_eq!(height(200, 63.0, 0.0), 56.0);
        assert!(height(0, 70.0, 1.0) < 70.0);
    }

    /// Villages of seed `soulgen` stand dry: one in a basin below sea level (#86), one in a
    /// lake; only a river may cross them.
    #[test]
    fn villages_stand_on_dry_land() {
        use soulgen_core::field::WorldModel;
        let seed = WorldSeed::new(-2_022_051_715);
        let model = crate::model::Model::new(&soulgen_config::Config::default(), seed).unwrap();
        let sites = sites(&SitesConfig::default());
        for (rx, rz) in [(-1, -9), (26, 5)] {
            let (cx, cz) = sites.candidate(&sites.kinds[0], rx, rz).unwrap();
            let (x, z) = (cx * 16 + 8, cz * 16 + 8);
            for dz in (-56..=56).step_by(8) {
                for dx in (-56..=56).step_by(8) {
                    let c = model.column(x + dx, z + dz);
                    assert!(
                        dx * dx + dz * dz > 56 * 56 || c.river > 0.0 || c.height > c.water_level,
                        "{},{}: {c:?}",
                        x + dx,
                        z + dz
                    );
                }
            }
        }
    }

    /// A file changing one option of a structure set keeps the set's other defaults.
    #[test]
    fn files_keep_each_sets_defaults() {
        let config = crate::config::schema()
            .resolve(
                soulgen_config::DEFAULT_PRESET,
                Some(("test.toml", "[sites.villages]\nradius_blocks = 60.0\n")),
            )
            .unwrap();
        let sites = config.section::<SitesConfig>().unwrap();
        assert_eq!(sites.villages.radius_blocks, 60.0);
        assert_eq!(sites.villages.spacing_chunks, 34);
        assert_eq!(sites.villages.salt, 10_387_312);
    }

    #[test]
    fn options_are_validated_with_their_paths() {
        let mut config = SitesConfig::default();
        config.igloos.separation_chunks = 32;
        let mut problems = Problems::new();
        config.rules(&mut problems);
        assert_eq!(
            problems.into_result().unwrap_err().0,
            ["sites.igloos.separation_chunks: must be below spacing_chunks"]
        );
    }
}
