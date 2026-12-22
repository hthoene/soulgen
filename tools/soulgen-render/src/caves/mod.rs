//! `soulgen-render caves`: the cave census of `docs/design/caves.md` section 1 on one or more
//! Anvil worlds side by side, a caver's walk census, walkable routes from the surface, the
//! spill scan and plan-view slices; with `--set`, the cave volume of a fixed set of areas.

mod enclose;
mod grid;
mod measure;
mod openings;
mod report;
mod set;
mod slice;
mod spill;
mod walk;
mod walls;

pub(crate) use set::level_seed;

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::args::Args;
use crate::world::{Area, World};

type Error = Box<dyn std::error::Error>;

/// One world to census: `[LABEL=]PATH[@X,Z]`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Spec {
    label: String,
    path: String,
    center: Option<(i32, i32)>,
}

impl Spec {
    fn parse(text: &str) -> Result<Self, Error> {
        let (label, rest) = match text.split_once('=') {
            Some((label, rest)) if !label.contains('/') => (Some(label.to_owned()), rest),
            _ => (None, text),
        };
        let (path, center) = match rest.rsplit_once('@') {
            Some((path, at)) => {
                let (x, z) = at
                    .split_once(',')
                    .ok_or_else(|| format!("{text}: @X,Z expected"))?;
                (path, Some((x.trim().parse()?, z.trim().parse()?)))
            }
            None => (rest, None),
        };
        let label = label.unwrap_or_else(|| {
            Path::new(path)
                .iter()
                .rev()
                .filter_map(|p| p.to_str())
                .find(|p| {
                    !matches!(
                        *p,
                        "world" | "region" | "dimensions" | "minecraft" | "overworld" | "."
                    )
                })
                .unwrap_or(path)
                .to_owned()
        });
        Ok(Self {
            label,
            path: path.to_owned(),
            center,
        })
    }
}

/// The `caves` command: writes the report and the slices, returns where they went.
pub(crate) fn run(args: &Args, threads: usize) -> Result<String, Error> {
    let specs = std::iter::once(&args.world)
        .chain(&args.more)
        .map(|s| Spec::parse(s))
        .collect::<Result<Vec<_>, _>>()?;
    let dir = PathBuf::from(args.out.as_deref().unwrap_or("."));
    std::fs::create_dir_all(&dir)?;
    if args.set.is_some() {
        return set::run(args, threads, &specs, &dir);
    }
    let size = args.size_or((1024, 1024));
    let mut columns = Vec::new();
    for spec in &specs {
        let started = Instant::now();
        let world = World::open(&spec.path)?;
        let area = match (spec.center, args.area()?) {
            (Some(center), _) => Area::centered(center, size),
            (None, Some(area)) => area,
            (None, None) => world.bounds()?.ok_or("the world has no generated chunks")?,
        };
        let column = census(args, threads, spec, &world, area, &dir)?;
        eprintln!(
            "{}: {} × {} blocks in {:.1} s",
            spec.label,
            area.width,
            area.depth,
            started.elapsed().as_secs_f64()
        );
        columns.push(column);
    }
    let text = report::render(&columns);
    let out = dir.join("caves.md");
    std::fs::write(&out, &text)?;
    print!("{}", report::summary(&text));
    Ok(out.display().to_string())
}

/// Everything about one world.
fn census(
    args: &Args,
    threads: usize,
    spec: &Spec,
    world: &World,
    area: Area,
    dir: &Path,
) -> Result<report::Column, Error> {
    let slices = args.slices.clone().unwrap_or_default();
    let (mut g, tally) = grid::load(world, area, &slices, threads)?;
    let census = measure::census(&mut g, &tally, threads);
    let seed = args.seed.map_or(1, i64::cast_unsigned);
    let walks = walk::walk(&g, &census.features, args.walks.unwrap_or(400), seed);
    let routes = walk::routes(&mut g, &census.features);
    let spills = spill::scan(&g, &tally.flowing, &tally.cover);
    let kept = slices
        .iter()
        .filter(|&&y| y >= g.ymin && y < g.ymin + grid::to_i32(g.h));
    for (&y, ids) in kept.zip(&tally.slices) {
        let file = dir.join(format!("caves-{}-y{y}.png", file_name(&spec.label)));
        let caption = format!(
            "{}  Y {y}  X {}..{}  Z {}..{}",
            spec.label,
            area.x0,
            area.x1(),
            area.z0,
            area.z1()
        );
        slice::render(&g, y, ids, &tally.block_names, &caption, &file)?;
        eprintln!("wrote {}", file.display());
    }
    Ok(report::column(
        &spec.label,
        &spec.path,
        area,
        &report::Measured {
            grid: &g,
            tally: &tally,
            census: &census,
            walks: &walks,
            routes: &routes,
            spills: &spills,
        },
    ))
}

fn file_name(label: &str) -> String {
    label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_specs() {
        let s = Spec::parse("coast=w/coast/world@672,-2240").unwrap();
        assert_eq!(
            (s.label.as_str(), s.path.as_str(), s.center),
            ("coast", "w/coast/world", Some((672, -2240)))
        );
        let s = Spec::parse("runs/vanilla/world/dimensions/minecraft/overworld/region").unwrap();
        assert_eq!((s.label.as_str(), s.center), ("vanilla", None));
    }
}
