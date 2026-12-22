//! `soulgen-render rivers`: whether the water of every planned river runs on from its source to
//! its mouth in a generated world.
//!
//! For each reach of the world model whose course lies in generated chunks, the columns in and
//! right beside its channel (and the start of the next reach's) are read from the world: a
//! column is wet where the first block down from above the planned level is water or ice, not
//! rock. Water runs on between wet columns side by side, level or down a fall. The check walks
//! the reach on connected water; where it must change to other water, the river is broken: a
//! **closed step** where the next water begins right there, behind a row of blocks, a **dry
//! gap** where the channel is dry for longer. How wide the water runs over each step is
//! measured too.

use std::fmt::Write as _;

use rustc_hash::{FxHashMap, FxHashSet};
use soulgen_core::course::Course;
use soulgen_core::field::WorldModel;
use soulgen_core::role::{Bounds, Reach, WaterBodies};
use soulgen_core::seed::WorldSeed;

use crate::args::Args;
use crate::material::Kind;
use crate::world::{ChunkIds, Loader, Registry, Resolver, World, parallel};

type Error = Box<dyn std::error::Error>;

/// How far beside the channel's edge water still counts as the river's, blocks.
const BESIDE: f64 = 5.0;
/// How far into the next reach the check follows, blocks.
const ONWARD: f64 = 20.0;
/// How far above the planned level the check looks for blocks over the water, blocks.
const ABOVE: i32 = 2;
/// How far below the planned level the river's water may stand, blocks.
const BELOW: i32 = 6;
/// Dry channel longer than this is a gap, not a closed step, blocks along the river.
const STEP: f64 = 4.0;
/// A source may trickle in this late, blocks.
const SOURCE: f64 = 8.0;
/// Steps along the river counted as one, blocks.
const CLUSTER: f64 = 3.0;

/// One place where a river breaks off.
struct Break {
    at: [f64; 2],
    level: f32,
    width: f64,
    /// How far the channel is dry, blocks along the river.
    dry: f64,
}

/// What the check found on one reach.
#[derive(Default)]
struct Found {
    length: f64,
    /// The channel's width halfway, blocks.
    width: f64,
    breaks: Vec<Break>,
    /// Per step down: the columns the water runs over side by side, and the channel's width.
    steps: Vec<(u32, f64)>,
}

/// A wet or dry column of the river's strip.
#[derive(Clone, Copy)]
struct Column {
    /// Blocks along the river.
    s: f64,
    /// Y of the water's surface block.
    y: i32,
}

/// The `rivers` command: prints the table; the breaks go to `--out` as CSV.
pub(crate) fn run(args: &Args, threads: usize) -> Result<String, Error> {
    let world = World::open(&args.world)?;
    let config = crate::config(args)?;
    let seed = crate::caves::level_seed(args.level_seed.as_deref().unwrap_or("soulgen"));
    let model = soulgen_world::model::Model::new(&config, WorldSeed::new(seed))?;
    let chunks: FxHashSet<(i32, i32)> = world
        .chunks()?
        .into_iter()
        .filter(|&(x, z)| match args.area() {
            Ok(Some(a)) => (a.x0..a.x1()).contains(&(x * 16)) && (a.z0..a.z1()).contains(&(z * 16)),
            _ => true,
        })
        .collect();
    let reaches = reaches(&model, &chunks);
    let registry = Registry::default();
    let mut found: Vec<(usize, Found)> = Vec::new();
    parallel(
        reaches.len(),
        threads,
        || (Loader::default(), Resolver::new(&registry)),
        |(loader, resolver), k| follow(&world, loader, resolver, &reaches[k]),
        |k, f| found.extend(f.map(|f| (k, f))),
    );
    found.sort_by_key(|&(k, _)| k);
    let mut list = String::from("x,z,level,width,dry\n");
    for b in found.iter().flat_map(|(_, f)| &f.breaks) {
        let [x, z] = b.at;
        let _ = writeln!(
            list,
            "{x:.0},{z:.0},{:.2},{:.1},{:.0}",
            b.level, b.width, b.dry
        );
    }
    print!("{}", report(&found));
    let out = args.out.as_deref().unwrap_or("rivers.csv");
    std::fs::write(out, list)?;
    Ok(out.to_owned())
}

/// The reaches of `model` near `chunks`, each with the one it flows into, if any.
fn reaches(
    model: &dyn WorldModel,
    chunks: &FxHashSet<(i32, i32)>,
) -> Vec<(Reach, Option<Reach>, bool)> {
    let key = |p: [f64; 2]| p.map(f64::to_bits);
    let mut tiles: Vec<(i32, i32)> = chunks.iter().map(|&(x, z)| (x >> 3, z >> 3)).collect();
    tiles.sort_unstable();
    tiles.dedup();
    let mut all: FxHashMap<[u64; 2], Reach> = FxHashMap::default();
    let mut bodies = WaterBodies::default();
    for (x, z) in tiles {
        let (x0, z0) = (f64::from(x * 128), f64::from(z * 128));
        bodies.clear();
        model.water_bodies(
            Bounds {
                x0: x0 - 128.0,
                z0: z0 - 128.0,
                x1: x0 + 256.0,
                z1: z0 + 256.0,
            },
            &mut bodies,
        );
        all.extend(bodies.reaches.iter().map(|r| (key(r.from), *r)));
    }
    let fed: FxHashSet<[u64; 2]> = all.values().map(|r| key(r.to)).collect();
    let mut out: Vec<_> = all
        .values()
        .map(|r| {
            (
                *r,
                all.get(&key(r.to)).copied(),
                !fed.contains(&key(r.from)),
            )
        })
        .collect();
    out.sort_by(|a, b| {
        (a.0.from[0], a.0.from[1])
            .partial_cmp(&(b.0.from[0], b.0.from[1]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// The length of `reach`'s course, blocks.
fn length(reach: &Reach) -> f64 {
    let points: Vec<[f64; 2]> = (0..=32).map(|k| reach.point(f64::from(k) / 32.0)).collect();
    points
        .windows(2)
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum()
}

/// Follows the water along `reach`; `None` where its strip is not all generated.
fn follow(
    world: &World,
    loader: &mut Loader,
    resolver: &mut Resolver<'_>,
    (reach, next, source): &(Reach, Option<Reach>, bool),
) -> Option<Found> {
    let long = length(reach);
    let parts: Vec<(&Reach, Course, f64, f64)> = std::iter::once((reach, 0.0, long))
        .chain(next.iter().map(|n| (n, long, length(n))))
        .map(|(r, from, l)| (r, r.course(), from, l))
        .collect();
    let end = long + if next.is_some() { ONWARD } else { 0.0 };
    let pad = reach.reach_blocks() * 0.5 + BESIDE + 1.0;
    let b = reach.course().bounds;
    let (x0, z0) = (block(b.x0 - pad - ONWARD), block(b.z0 - pad - ONWARD));
    let (x1, z1) = (block(b.x1 + pad + ONWARD), block(b.z1 + pad + ONWARD));
    let mut loaded: FxHashMap<(i32, i32), ChunkIds> = FxHashMap::default();
    let mut wet: FxHashMap<(i32, i32), Column> = FxHashMap::default();
    let ice = ["ice", "packed_ice", "blue_ice", "frosted_ice"]
        .map(|n| resolver.block(&format!("minecraft:{n}"), ""));
    for z in z0..=z1 {
        for x in x0..=x1 {
            let (cx, cz) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
            // The channel the column lies most inside of.
            let near = parts
                .iter()
                .filter_map(|(r, course, from, l)| {
                    let (d, t) = course.nearest(cx, cz);
                    let half = r.width_at(t) * 0.5;
                    (d < half + BESIDE).then_some((d - half, from + t * l, *r, t, *l))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, s, r, t, l)) = near else {
                continue;
            };
            if s > end {
                continue;
            }
            let pos = (x >> 4, z >> 4);
            let ids = loaded
                .entry(pos)
                .or_insert_with(|| ChunkIds::load(world, loader, resolver, pos));
            if !ids.full {
                if s <= long {
                    return None;
                }
                continue;
            }
            let top = block(f64::from(r.level_at((t - 6.0 / l).max(0.0)))) + ABOVE;
            let bottom = block(f64::from(r.level_at((t + 6.0 / l).min(1.0)))) - BELOW;
            let [lx, lz] = [x, z].map(|v| usize::try_from(v & 15).unwrap_or(0));
            let surface = (bottom..=top).rev().find_map(|y| {
                let id = ids.at(lx, y, lz)?;
                match resolver.material(id).kind {
                    Kind::Air | Kind::Cover | Kind::Foliage => None,
                    Kind::Water | Kind::WaterPlant => Some(Some(y)),
                    Kind::Solid | Kind::Trunk => Some(ice.contains(&id).then_some(y)),
                }
            });
            if let Some(Some(y)) = surface {
                wet.insert((x, z), Column { s, y });
            }
        }
    }
    let mut found = Found {
        length: long,
        width: reach.width_at(0.5),
        ..Found::default()
    };
    let bodies = connected(&wet);
    // The river on as few connected bodies of water as cover it.
    let mut at = 0.0_f64;
    let mut first = true;
    while at < long - 1.0 {
        let on = bodies
            .iter()
            .filter(|b| b[0] <= at + 1.0 && b[1] > at + 1.0)
            .max_by(|a, b| a[1].total_cmp(&b[1]));
        let (from, body) = match on {
            Some(b) => (at, *b),
            None => match bodies
                .iter()
                .filter(|b| b[0] > at && b[1] > b[0] + 1.0)
                .min_by(|a, b| a[0].total_cmp(&b[0]))
            {
                Some(b) => (b[0], *b),
                None => (end, [end, end]),
            },
        };
        let dry = (from - at).min(long - at);
        let spring = first && if *source { dry <= SOURCE } else { dry <= 0.0 };
        if !spring {
            let t = (at / long).min(1.0);
            found.breaks.push(Break {
                at: reach.point(t),
                level: reach.level_at(t),
                width: reach.width_at(t),
                dry,
            });
        }
        (at, first) = (body[1], false);
    }
    steps(&wet, reach, long, &mut found.steps);
    Some(found)
}

/// The connected bodies of water of `wet`: how far along the river each reaches.
fn connected(wet: &FxHashMap<(i32, i32), Column>) -> Vec<[f64; 2]> {
    let mut seen: FxHashSet<(i32, i32)> = FxHashSet::default();
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for &start in wet.keys() {
        if !seen.insert(start) {
            continue;
        }
        stack.push(start);
        let mut body = [f64::INFINITY, f64::NEG_INFINITY];
        while let Some((x, z)) = stack.pop() {
            let s = wet[&(x, z)].s;
            body = [body[0].min(s), body[1].max(s)];
            for n in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if wet.contains_key(&n) && seen.insert(n) {
                    stack.push(n);
                }
            }
        }
        out.push(body);
    }
    out
}

/// How wide the water runs over each step of the river.
fn steps(wet: &FxHashMap<(i32, i32), Column>, reach: &Reach, long: f64, out: &mut Vec<(u32, f64)>) {
    let mut edges: Vec<f64> = Vec::new();
    for (&(x, z), c) in wet {
        if c.s < long
            && [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)]
                .iter()
                .any(|n| wet.get(n).is_some_and(|n| n.y < c.y))
        {
            edges.push(c.s);
        }
    }
    edges.sort_by(f64::total_cmp);
    let mut k = 0;
    while k < edges.len() {
        let mut n = k + 1;
        while n < edges.len() && edges[n] - edges[n - 1] < CLUSTER {
            n += 1;
        }
        let width = reach.width_at((edges[k] / long).min(1.0));
        out.push((u32::try_from(n - k).unwrap_or(u32::MAX), width));
        k = n;
    }
}

/// The table: breaks per kilometre by the river's width.
fn report(found: &[(usize, Found)]) -> String {
    let mut out = String::from(
        "| river width | km | closed steps | per km | dry gaps | per km | dry blocks | steps with \
         flow | median width of the flow |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    let classes = [(0.0, 4.0), (4.0, 8.0), (8.0, 16.0), (16.0, 1e9), (0.0, 1e9)];
    for (lo, hi) in classes {
        let within = |w: f64| (lo..hi).contains(&w);
        let km: f64 = found
            .iter()
            .filter(|(_, f)| within(f.width))
            .map(|(_, f)| f.length)
            .sum::<f64>()
            / 1000.0
            + 0.0;
        let breaks: Vec<&Break> = found
            .iter()
            .flat_map(|(_, f)| &f.breaks)
            .filter(|b| within(b.width))
            .collect();
        let gaps = breaks.iter().filter(|b| b.dry > STEP).count();
        let closed = breaks.len() - gaps;
        let dry = breaks.iter().map(|b| b.dry).sum::<f64>() + 0.0;
        let mut widths: Vec<u32> = found
            .iter()
            .flat_map(|(_, f)| &f.steps)
            .filter(|s| within(s.1))
            .map(|s| s.0)
            .collect();
        widths.sort_unstable();
        let name = match (lo, hi) {
            (0.0, h) if h > 1e8 => "all".to_owned(),
            (l, h) if h > 1e8 => format!("{l:.0}+"),
            (l, h) => format!("{l:.0}–{h:.0}"),
        };
        #[expect(clippy::cast_precision_loss, reason = "a few thousand breaks")]
        let per = |n: usize| if km > 0.0 { n as f64 / km } else { 0.0 };
        let _ = writeln!(
            out,
            "| {name} | {km:.2} | {closed} | {:.1} | {gaps} | {:.1} | {dry:.0} | {} | {} |",
            per(closed),
            per(gaps),
            widths.len(),
            widths.get(widths.len() / 2).copied().unwrap_or(0),
        );
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "block positions, clamped to i32 first"
)]
fn block(v: f64) -> i32 {
    v.floor().clamp(-1e9, 1e9) as i32
}
