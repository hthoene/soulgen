//! The pacing census: how often a walker meets something, the "density of wonder" of
//! `docs/design/fantasy-nature.md` (section 1). Straight from the world model, no server needed.
//!
//! Random straight walks start on land inside an area and go up to [`WALK_LENGTH`] blocks or
//! until the sea, one sample every [`STEP`] blocks. A walker meets what lies within [`SIGHT`]
//! blocks of the path: rivers and lakes it crosses, steep slopes and cliffs, a change of
//! landform, and the sights of every [`Sights`] source (rock features today, the wonders of the
//! wonder layer later). The same kind of event within [`MERGE`] blocks counts once; "every X
//! blocks" is the distance walked over the count.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::WonderTier;
use soulgen_world::nature::{Kind, Sites};
use soulgen_world::wonders::Wonders;

/// Blocks between two samples of a walk.
const STEP: f64 = 4.0;
/// The longest walk, in blocks.
const WALK_LENGTH: f64 = 3000.0;
/// How far from the path a walker notices a sight, in blocks.
const SIGHT: i32 = 32;
/// The same kind of event within this many blocks of the last counts once.
const MERGE: f64 = 96.0;
/// Samples sampled together along a walk.
const BATCH: usize = 64;
/// Relief is measured over windows of this many samples (256 blocks)...
const RELIEF_WINDOW: usize = 64;
/// ...starting every this many samples (128 blocks).
const RELIEF_STRIDE: usize = 32;
/// A slope: at least this many blocks up or down within [`SLOPE_SAMPLES`] samples (64 blocks).
const SLOPE_RISE: f32 = 20.0;
const SLOPE_SAMPLES: usize = 16;
/// A cliff: at least this many blocks up or down within [`CLIFF_SAMPLES`] samples (32 blocks).
const CLIFF_RISE: f32 = 30.0;
const CLIFF_SAMPLES: usize = 8;
/// The fields a walk samples.
const FIELDS: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::WaterLevel,
    Field::River,
    Field::Landform,
]);

/// How much a sight stands out (the tiers of the plan's section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// Clearings, ponds, rock groups: one always in view.
    Small,
    /// Lakes, waterfalls, arches, cliffs.
    Notable,
    /// Floating islands, volcanoes, giant arches.
    Highlight,
    /// Worth an expedition.
    Legendary,
}

impl Tier {
    const ALL: [Self; 4] = [Self::Small, Self::Notable, Self::Highlight, Self::Legendary];

    /// The row's label and the plan's target mean gap while walking.
    const fn row(self) -> (&'static str, &'static str) {
        match self {
            Self::Small => ("a small sight", "150–250 blocks"),
            Self::Notable => ("a notable (lake, cliff, notable sight)", "400–700 blocks"),
            Self::Highlight => ("a highlight", "1–1.5 km"),
            Self::Legendary => ("a legendary sight", "about 1 per 36 km²"),
        }
    }
}

/// One sight a [`Sights`] source places.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sight {
    pub(crate) x: i32,
    pub(crate) z: i32,
    /// Its kind, as a row of the report (`spires`, later `floating_islands`, ...).
    pub(crate) kind: &'static str,
    pub(crate) tier: Tier,
    /// Its size in blocks (height or span), for the largest formation.
    pub(crate) size: i32,
}

/// Where sights come from: the hook for every layer that places sights. The natural features
/// are one; the wonder layer (W1-a) adds its own, and its overlay map reads the same sights.
pub(crate) trait Sights: Sync {
    /// Adds the sights within the blocks `x0..=x1` by `z0..=z1` to `out`.
    fn around(&self, area: [i32; 4], out: &mut Vec<Sight>);
}

/// The natural rock features: tors, erratics, spires, arches and termite mounds (boulders and
/// scree are ground cover, not sights). Arches and spires of at least 14 blocks are notable, and
/// so is each rock garden as a whole (its members are not counted apart).
impl Sights for Sites {
    fn around(&self, area: [i32; 4], out: &mut Vec<Sight>) {
        for (x, z, r, kind) in self.gardens(area) {
            out.push(Sight {
                x,
                z,
                kind: kind.name(),
                tier: Tier::Notable,
                size: r,
            });
        }
        for site in Sites::around(self, area) {
            if self.in_garden(&site) {
                continue;
            }
            let tier = match site.kind {
                Kind::Boulders | Kind::Scree => continue,
                Kind::Arch => Tier::Notable,
                Kind::Spire if site.size >= 14 => Tier::Notable,
                Kind::Erratic | Kind::Tor | Kind::Spire | Kind::Mounds | Kind::DeadTree => {
                    Tier::Small
                }
            };
            out.push(Sight {
                x: site.x,
                z: site.z,
                kind: site.kind.name(),
                tier,
                size: site.size,
            });
        }
    }
}

/// The wonders: highlights and legendary sights.
impl Sights for Wonders {
    fn around(&self, area: [i32; 4], out: &mut Vec<Sight>) {
        let mut found = Vec::new();
        Wonders::around(self, area, &mut found);
        for w in found {
            let Some(kind) = self.kind(w.kind) else {
                continue;
            };
            out.push(Sight {
                x: w.x,
                z: w.z,
                kind: kind.name(),
                tier: match kind.tier() {
                    WonderTier::Highlight => Tier::Highlight,
                    WonderTier::Legendary => Tier::Legendary,
                },
                size: w.size,
            });
        }
    }
}

/// What the model itself shows a walker.
#[derive(Debug, Clone, Copy)]
enum Event {
    River,
    Lake,
    Slope,
    Cliff,
    Landform,
}

impl Event {
    const ALL: [Self; 5] = [
        Self::River,
        Self::Lake,
        Self::Slope,
        Self::Cliff,
        Self::Landform,
    ];

    /// The row's label and the plan's target, if it has one.
    const fn row(self) -> (&'static str, &'static str) {
        match self {
            Self::River => ("a river", ""),
            Self::Lake => ("a lake", "2–4 km"),
            Self::Slope => ("a slope of ≥ 20 blocks within 64 blocks", ""),
            Self::Cliff => ("a cliff of ≥ 30 blocks within 32 blocks", ""),
            Self::Landform => ("a change of landform", ""),
        }
    }

    /// Lakes and cliffs are notable.
    const fn tier(self) -> Option<Tier> {
        match self {
            Self::Lake | Self::Cliff => Some(Tier::Notable),
            Self::River | Self::Slope | Self::Landform => None,
        }
    }
}

/// What to measure.
pub(crate) struct Request<'a> {
    /// The world's seed: the walks differ per seed.
    pub(crate) seed: i64,
    /// Walks start in the blocks `x0..x0 + width` by `z0..z0 + depth`.
    pub(crate) start: [i32; 4],
    pub(crate) walks: usize,
    pub(crate) threads: usize,
    pub(crate) sights: &'a [&'a dyn Sights],
}

/// The tally of one or more walks.
#[derive(Debug, Default)]
struct Tally {
    walked: f64,
    events: [u32; Event::ALL.len()],
    tiers: [u32; Tier::ALL.len()],
    kinds: BTreeMap<&'static str, u32>,
    /// Relief within every 256-block window, in blocks.
    relief: Vec<f32>,
    /// The largest sight met: (size, kind).
    largest: Option<(i32, &'static str)>,
}

impl Tally {
    fn add(&mut self, other: Tally) {
        self.walked += other.walked;
        for (a, b) in self.events.iter_mut().zip(other.events) {
            *a += b;
        }
        for (a, b) in self.tiers.iter_mut().zip(other.tiers) {
            *a += b;
        }
        for (kind, n) in other.kinds {
            *self.kinds.entry(kind).or_default() += n;
        }
        self.relief.extend(other.relief);
        self.largest = self.largest.max(other.largest);
    }
}

/// The numbers of one seed.
pub(crate) struct Census {
    walks: usize,
    tally: Tally,
}

/// Walks over `model` as `request` says.
pub(crate) fn run(model: &dyn WorldModel, request: &Request<'_>) -> Census {
    let starts = starts(model, request);
    let mut tally = Tally::default();
    let walks = parallel(starts.len(), request.threads, |i| {
        let mut scratch = Scratch::default();
        walk(model, request.sights, starts[i], &mut scratch)
    });
    for t in walks {
        tally.add(t);
    }
    Census {
        walks: starts.len(),
        tally,
    }
}

/// A mixing hash: the random numbers of the walks.
fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

/// `f` of `0..count` on `threads` threads, in order.
fn parallel<T: Send>(count: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count {
                return done;
            }
            done.push((i, f(i)));
        }
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.clamp(1, count.max(1)))
            .map(|_| scope.spawn(work))
            .collect();
        workers
            .into_iter()
            .filter_map(|w| w.join().ok())
            .flatten()
            .collect()
    });
    all.sort_unstable_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, t)| t).collect()
}

/// The start and direction of every walk: random points on land (at least 2 blocks above the
/// sea), the same for every thread count. Candidates are tried in parallel, a batch at a time:
/// the first look at a region builds the model's caches there, which is most of the cost.
fn starts(model: &dyn WorldModel, request: &Request<'_>) -> Vec<([i32; 2], f64)> {
    let [x0, z0, width, depth] = request.start;
    let sea = sea(model);
    let (width, depth) = (
        u64::from(width.unsigned_abs()).max(1),
        u64::from(depth.unsigned_abs()).max(1),
    );
    let candidate = |k: u64| {
        #[expect(clippy::cast_sign_loss, reason = "the seed's bits, mixed")]
        let r = mix(k ^ (request.seed as u64) << 32);
        let dx = i32::try_from(r % width).ok()?;
        let dz = i32::try_from((r >> 20) % depth).ok()?;
        let (x, z) = (x0.saturating_add(dx), z0.saturating_add(dz));
        if model.column(x, z).height < sea + 2.0 {
            return None;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "24 random bits, exact in an f64"
        )]
        let angle = (r >> 40) as f64 / f64::from(1 << 24) * std::f64::consts::TAU;
        Some(([x, z], angle))
    };
    let batch = (request.walks * 2).max(64);
    let mut out = Vec::with_capacity(request.walks);
    // Gives up after many tries over water (an area all ocean).
    let mut tried = 0;
    while out.len() < request.walks && tried < request.walks * 1000 {
        let first = tried as u64 + 1;
        out.extend(
            parallel(batch, request.threads, |i| candidate(first + i as u64))
                .into_iter()
                .flatten(),
        );
        tried += batch;
    }
    out.truncate(request.walks);
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sea levels are small integers, exact in an f32"
)]
fn sea(model: &dyn WorldModel) -> f32 {
    model.sea_level() as f32
}

/// Buffers a walk reuses.
#[derive(Default)]
struct Scratch {
    positions: Vec<[i32; 2]>,
    samples: Vec<ColumnSample>,
    heights: Vec<f32>,
    sights: Vec<Sight>,
    seen: Vec<[i32; 2]>,
}

/// One walk from `start` in direction `angle`.
fn walk(
    model: &dyn WorldModel,
    sources: &[&dyn Sights],
    ([x0, z0], angle): ([i32; 2], f64),
    s: &mut Scratch,
) -> Tally {
    let sea = sea(model);
    let (dx, dz) = (angle.cos(), angle.sin());
    let mut tally = Tally::default();
    let mut last_event = [f64::NEG_INFINITY; Event::ALL.len()];
    let mut last_tier = [f64::NEG_INFINITY; Tier::ALL.len()];
    let mut last_kind: BTreeMap<&'static str, f64> = BTreeMap::new();
    s.heights.clear();
    s.seen.clear();
    let mut landform = None;
    let mut d = 0.0;
    'walk: while d < WALK_LENGTH {
        s.positions.clear();
        let mut ahead = d;
        while s.positions.len() < BATCH && ahead < WALK_LENGTH {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "start plus at most WALK_LENGTH blocks"
            )]
            s.positions.push([
                (f64::from(x0) + dx * ahead) as i32,
                (f64::from(z0) + dz * ahead) as i32,
            ]);
            ahead += STEP;
        }
        s.samples.clear();
        s.samples.resize(s.positions.len(), ColumnSample::default());
        model.sample(&s.positions, FIELDS, &mut s.samples);
        sights_near(sources, &s.positions, &mut s.sights);
        for (&[x, z], c) in s.positions.iter().zip(&s.samples) {
            if c.height < sea - 1.0 && c.water_level <= sea + 0.5 {
                break 'walk; // the sea
            }
            let mut events = [false; Event::ALL.len()];
            let wet = c.water_level > c.height;
            events[Event::River as usize] = wet && c.river > 0.5;
            events[Event::Lake as usize] = wet && c.river <= 0.5 && c.water_level > sea + 0.5;
            s.heights.push(c.height);
            let back = |n: usize| s.heights.len().checked_sub(n + 1).map(|i| s.heights[i]);
            events[Event::Slope as usize] =
                back(SLOPE_SAMPLES).is_some_and(|h| (c.height - h).abs() >= SLOPE_RISE);
            events[Event::Cliff as usize] =
                back(CLIFF_SAMPLES).is_some_and(|h| (c.height - h).abs() >= CLIFF_RISE);
            events[Event::Landform as usize] = landform.is_some_and(|l| l != c.landform);
            landform = Some(c.landform);

            let mut tiers = [false; Tier::ALL.len()];
            for (event, &on) in Event::ALL.into_iter().zip(&events) {
                if !on {
                    continue;
                }
                let last = &mut last_event[event as usize];
                if d - *last > MERGE {
                    tally.events[event as usize] += 1;
                }
                *last = d;
                if let Some(tier) = event.tier() {
                    tiers[tier as usize] = true;
                }
            }
            for sight in &s.sights {
                let at = [sight.x, sight.z];
                if (sight.x - x).abs() > SIGHT
                    || (sight.z - z).abs() > SIGHT
                    || s.seen.contains(&at)
                {
                    continue;
                }
                s.seen.push(at);
                tiers[sight.tier as usize] = true;
                let last = last_kind.entry(sight.kind).or_insert(f64::NEG_INFINITY);
                if d - *last > MERGE {
                    *tally.kinds.entry(sight.kind).or_default() += 1;
                }
                *last = d;
                tally.largest = tally.largest.max(Some((sight.size, sight.kind)));
            }
            for (tier, on) in tiers.into_iter().enumerate() {
                if on {
                    if d - last_tier[tier] > MERGE {
                        tally.tiers[tier] += 1;
                    }
                    last_tier[tier] = d;
                }
            }
            d += STEP;
        }
    }
    tally.walked = d;
    relief(&s.heights, &mut tally.relief);
    tally
}

/// The sights of `sources` near the samples at `positions` (a superset of those within
/// [`SIGHT`] of one of them), into `out`.
fn sights_near(sources: &[&dyn Sights], positions: &[[i32; 2]], out: &mut Vec<Sight>) {
    let mut area = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for &[x, z] in positions {
        area = [
            area[0].min(x),
            area[1].min(z),
            area[2].max(x),
            area[3].max(z),
        ];
    }
    out.clear();
    if positions.is_empty() {
        return;
    }
    let area = [
        area[0] - SIGHT,
        area[1] - SIGHT,
        area[2] + SIGHT,
        area[3] + SIGHT,
    ];
    for source in sources {
        source.around(area, out);
    }
}

/// Adds the relief (highest minus lowest) of every window of `heights` to `out`.
fn relief(heights: &[f32], out: &mut Vec<f32>) {
    if heights.len() > RELIEF_WINDOW {
        for w in heights.windows(RELIEF_WINDOW).step_by(RELIEF_STRIDE) {
            let (lo, hi) = w
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
            out.push(hi - lo);
        }
    }
}

/// The report: the plan's section 1 table, one column per seed.
pub(crate) fn report(heading: &str, censuses: &mut [(i64, Census)]) -> String {
    for (_, c) in censuses.iter_mut() {
        c.tally.relief.sort_by(f32::total_cmp);
    }
    let mut out = format!("{heading}\n| What a walker meets |");
    for (seed, _) in censuses.iter() {
        let _ = write!(out, " Seed {seed} |");
    }
    out.push_str(" Target |\n|---|");
    for _ in censuses.iter() {
        out.push_str("---:|");
    }
    out.push_str("---|\n");
    let row = |out: &mut String, label: &str, target: &str, cell: &dyn Fn(&Census) -> String| {
        let _ = write!(out, "| {label} |");
        for (_, c) in censuses.iter() {
            let _ = write!(out, " {} |", cell(c));
        }
        let _ = writeln!(out, " {target} |");
    };
    row(&mut out, "walks, distance over land", "", &|c| {
        format!("{}, {:.0} km", c.walks, c.tally.walked / 1000.0)
    });
    for event in Event::ALL {
        let (label, target) = event.row();
        row(&mut out, label, target, &|c| {
            every(c.tally.walked, c.tally.events[event as usize])
        });
    }
    for tier in Tier::ALL {
        let (label, target) = tier.row();
        row(&mut out, label, target, &|c| {
            every(c.tally.walked, c.tally.tiers[tier as usize])
        });
    }
    let mut kinds: Vec<&'static str> = censuses
        .iter()
        .flat_map(|(_, c)| c.tally.kinds.keys().copied())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        row(&mut out, &format!("sight: {kind}"), "", &|c| {
            every(
                c.tally.walked,
                c.tally.kinds.get(kind).copied().unwrap_or(0),
            )
        });
    }
    row(
        &mut out,
        "largest sight met",
        "",
        &|c| match c.tally.largest {
            Some((size, kind)) => format!("{kind} {size}"),
            None => "none".to_owned(),
        },
    );
    row(
        &mut out,
        "relief within 256 blocks, p10 / **p50** / p90 / p99",
        "p50 20–25, p90 60",
        &|c| {
            let p = |q: f64| percentile(&c.tally.relief, q);
            format!(
                "{:.0} / **{:.0}** / {:.0} / {:.0}",
                p(0.1),
                p(0.5),
                p(0.9),
                p(0.99)
            )
        },
    );
    out
}

/// "every N blocks" or "every N.N km".
fn every(walked: f64, count: u32) -> String {
    if count == 0 {
        return "never".to_owned();
    }
    let gap = walked / f64::from(count);
    if gap < 1000.0 {
        format!("every {gap:.0} blocks")
    } else {
        format!("every {:.1} km", gap / 1000.0)
    }
}

/// The `q` quantile of the sorted `values` (0 if empty).
fn percentile(values: &[f32], q: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into the slice, 0..len"
    )]
    let i = ((values.len().saturating_sub(1)) as f64 * q) as usize;
    values.get(i).copied().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_and_percentiles() {
        assert_eq!(every(5000.0, 0), "never");
        assert_eq!(every(5000.0, 10), "every 500 blocks");
        assert_eq!(every(27_000.0, 1), "every 27.0 km");
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.5) - 3.0).abs() < f32::EPSILON);
        assert!(percentile(&[], 0.5).abs() < f32::EPSILON);
    }
}
