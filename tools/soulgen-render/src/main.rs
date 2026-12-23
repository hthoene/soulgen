//! `soulgen-render`: pictures of Anvil worlds (Vanilla or SoulGen) for judging terrain.
//!
//! ```text
//! soulgen-render maps    <world> [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] [--only surface,biomes,height] [--out DIR]
//! soulgen-render section <world> --from X,Z --to X,Z [--ymin Y] [--ymax Y] [--zoom N] [--out FILE]
//! soulgen-render caves   <world>... [--area X0,Z0,X1,Z1 | --center X,Z | --size W[,D]] [--slice Y,...] [--walks N] [--seed N] [--set representative [--level-seed S]] [--out DIR]
//! soulgen-render iso     <world> [--center X,Z] [--size W[,D]] [--zoom N] [--rotate 0-3] [--ymin Y] [--ymax Y] [--out FILE]
//! soulgen-render fields  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] [--only MAPS] [--from X,Z --to X,Z] [--vanilla DIR] [--out DIR]
//! soulgen-render census  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] --vanilla DIR [--dimension NAME] [--out FILE]
//! soulgen-render pacing  [--seeds N,...] [--preset NAME] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--walks N] [--out FILE]
//! soulgen-render rivers  <world> [--area X0,Z0,X1,Z1] [--level-seed S] [--preset NAME] [--config FILE] [--out FILE]
//! soulgen-render trees   [--seed N] [--config FILE] [--zoom N] [--out DIR]
//! soulgen-render spawn   [--seed N] [--config FILE]
//! ```
#![forbid(unsafe_code)]

mod args;
mod biome;
mod canvas;
mod caves;
mod census;
mod column;
mod fields;
mod font;
mod iso;
mod maps;
mod material;
mod pacing;
mod rivers;
mod section;
mod table;
mod trees;
mod volume;
mod world;

use std::path::{Path, PathBuf};
use std::time::Instant;

use args::Args;
use world::{Area, World};

const USAGE: &str = "\
soulgen-render: pictures of Anvil worlds (the overworld of a world folder, or a region folder)

USAGE:
  soulgen-render maps    <world> [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N]
                                 [--only surface,biomes,height] [--out DIR]
      Top-down surface (shaded relief, water depth), biome map with legend and height map
      with contour lines: DIR/surface.png, biomes.png, height.png (default DIR: .).
      Default area: every generated chunk; default scale: fits into 4096 pixels.
  soulgen-render section <world> --from X,Z --to X,Z [--ymin Y] [--ymax Y] [--zoom N] [--out FILE]
      Vertical cut along a line (default zoom 2 pixels per block, FILE section.png).
  soulgen-render iso     <world> [--center X,Z] [--size W[,D]] [--zoom N] [--rotate 0-3]
                                 [--ymin Y] [--ymax Y] [--out FILE]
      Isometric 3D view (default centre 0,0, size 256, 4 pixels per block edge, seen from
      the south-east; --rotate turns the view by quarter turns; FILE iso.png).
  soulgen-render caves   <world>... [--area X0,Z0,X1,Z1 | --center X,Z | --size W[,D]]
                         [--slice Y,...] [--walks N] [--seed N] [--out DIR]
      Cave census (docs/design/caves.md, section 1) of one or more worlds side by side, as
      Markdown in DIR/caves.md (default DIR: .; the summary is printed): cave air by depth and
      height, openness, systems, room cores, water and lava bodies, drops, 128-block tiles,
      dressing, ores exposed to cave air, cave biomes, structure starts; a caver's walk census
      (--walks N random walks, default 400, --seed for their starts) per tier of sight;
      walkable routes from the surface to every sight and the nearest entrance from land; the
      spill scan (water next to air beside or below it). --slice Y,... draws plan views
      DIR/caves-<label>-y<Y>.png. Each world is [LABEL=]PATH[@X,Z]: @X,Z centres an area of
      --size (default 1024) there; a world labelled vanilla is the base of the ratios. About
      0.4 GB of memory per km² (one byte per block).
      Cave space is what lies below each column's highest terrain block, except open sky
      under overhangs, arches and floating islands (blocks from which 2 of the 8 horizontal
      directions see open sky within 64 blocks); cave air and cave water count apart.
      --set representative [--level-seed S] [--preset NAME] [--config FILE]: instead of all
      that, the cave volume of every world on the 18 areas of 512 × 512 blocks that tuning
      measures (scripts/cave-census.sh generates them), as DIR/caves-set.md: cave air, water
      and both per area, per cave province (each 128-block tile by the province at its centre
      in SoulGen's model of level seed S, default soulgen) and as the world's mean weighted
      by each province's land share, plus the tiles' spread of room and hall air and the
      openings of caves on dry land (per km², broken ground, cave air near the ground; each
      opening's place in DIR/openings-WORLD.csv) and the flat walls of caves and pits (per
      km² by size; each one's place in DIR/walls-WORLD.csv). --set FILE: the areas of a file
      of NAME X Z lines instead.
  soulgen-render fields  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]]
                         [--scale N] [--only MAPS] [--from X,Z --to X,Z [--zoom N]]
                         [--vanilla DIR] [--out DIR]
      Maps of SoulGen's world model, no server or world needed: DIR/<map>.png. MAPS: height,
      water, landform, biomes (needs --vanilla), climate (= temperature, humidity,
      continentalness, erosion, ridges) or any field (river, water_level, ...); default
      height,water,temperature,humidity,landform. Default seed 0, configuration the defaults,
      area 8192 blocks around 0,0, scale fits into 2048 pixels. With --from and --to also DIR/section.png: a cut through the model's ground
      and water along that line (default zoom 1 pixel per block).
  soulgen-render census  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]]
                         [--scale N] --vanilla DIR [--dimension NAME] [--out FILE]
      Biome census of SoulGen's world model: share, patch sizes and distance to the nearest
      patch of every biome Vanilla's table chooses, at the surface and in caves, as Markdown
      (FILE, default: printed). Default area 32768 blocks around 0,0, scale fits into 2048
      columns.
  soulgen-render pacing  [--seeds N,...] [--preset NAME] [--config FILE]
                         [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--walks N] [--out FILE]
      Pacing census of SoulGen's world model (docs/design/fantasy-nature.md, section 1): random
      straight walks over land, up to 3 km each or until the sea; how often a walker meets a
      river, a lake, a slope, a cliff, a sight of each tier and kind, and the relief within
      256 blocks, per seed, as Markdown (FILE, default: printed). Default seeds 1,2, 400 walks
      per seed starting in the 24000 blocks around 0,0.
  soulgen-render rivers  <world> [--area X0,Z0,X1,Z1] [--level-seed S] [--preset NAME]
                         [--config FILE] [--out FILE]
      Whether every planned river of SoulGen's model (level seed S, default soulgen) runs on in
      the world's generated chunks: closed steps (the water starts anew right behind a row of
      blocks) and dry gaps per km of river, and how wide the water runs over its steps, by
      river width, as a Markdown table; each break as a line of FILE (default rivers.csv).
  soulgen-render trees   [--seed N] [--config FILE] [--zoom N] [--out DIR]
      Gallery of SoulGen's tree species, no server or world needed: each species alone on a
      flat 64 x 64 plot of its home biome, drawn isometric (default zoom 6):
      DIR/trees-<species>.png. The configuration's [trees] section applies.

  soulgen-render spawn   [--seed N] [--config FILE]
      Where SoulGen starts a new world's spawn search: X Y Z and the column's fields.

  --preset NAME     a built-in preset (default, calm, ...); --config then names a preset file
                    on top of it, as on a server
  --vanilla DIR     Vanilla's data from scripts/vanilla-data.sh (its biome table)
  --dimension NAME  the dimension's biome table (default overworld)

  --threads N   worker threads (default: all cores)
";

fn main() -> std::process::ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() || raw.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return std::process::ExitCode::SUCCESS;
    }
    match run(&raw) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(raw: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse(raw)?;
    let threads = match args.threads {
        Some(n) => n,
        None => std::thread::available_parallelism().map_or(4, std::num::NonZero::get),
    };
    let started = Instant::now();
    if args.command == "spawn" {
        return spawn(&args);
    }
    if args.command == "caves" {
        let out = caves::run(&args, threads)?;
        println!("wrote {out} in {:.2} s", started.elapsed().as_secs_f64());
        return Ok(());
    }
    if args.command == "rivers" {
        let out = rivers::run(&args, threads)?;
        println!("wrote {out} in {:.2} s", started.elapsed().as_secs_f64());
        return Ok(());
    }
    if matches!(
        args.command.as_str(),
        "fields" | "census" | "pacing" | "trees"
    ) {
        let out = match args.command.as_str() {
            "fields" => render_fields(&args, threads)?,
            "census" => census(&args, threads)?,
            "pacing" => pacing(&args, threads)?,
            _ => render_trees(&args, threads)?,
        };
        println!("wrote {out} in {:.2} s", started.elapsed().as_secs_f64());
        return Ok(());
    }
    let world = World::open(&args.world)?;
    let written = match args.command.as_str() {
        "maps" => {
            let area = match args.area()? {
                Some(area) => area,
                None => world.bounds()?.ok_or("the world has no generated chunks")?,
            };
            let longest = area.width.max(area.depth);
            let scale = args.scale.unwrap_or_else(|| longest.div_ceil(4096)).max(1);
            let dir = PathBuf::from(args.out.as_deref().unwrap_or("."));
            maps::render(&world, area, scale, threads, args.only()?, &dir)?;
            dir.display().to_string()
        }
        "section" => {
            let cut = section::Cut {
                from: args.from.ok_or("section needs --from X,Z")?,
                to: args.to.ok_or("section needs --to X,Z")?,
                ymin: args.ymin,
                ymax: args.ymax,
                zoom: args.zoom.unwrap_or(2),
            };
            let out = PathBuf::from(args.out.as_deref().unwrap_or("section.png"));
            section::render(&world, cut, &out)?;
            out.display().to_string()
        }
        "iso" => {
            let area = args
                .area()?
                .unwrap_or_else(|| Area::centered((0, 0), (256, 256)));
            let view = iso::View {
                area,
                ymin: args.ymin,
                ymax: args.ymax,
                block: args.zoom.unwrap_or(4),
                rotate: args.rotate.unwrap_or(0),
            };
            let out = PathBuf::from(args.out.as_deref().unwrap_or("iso.png"));
            iso::render(&world, view, threads, &out)?;
            out.display().to_string()
        }
        other => return Err(format!("unknown command {other}").into()),
    };
    println!(
        "wrote {written} in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

type Error = Box<dyn std::error::Error>;

/// The configuration of `--preset` and `--config`: the preset with the file on top, or the
/// file alone (a complete configuration), or the defaults.
fn config(args: &Args) -> Result<soulgen_config::Config, Error> {
    let file = match &args.config {
        Some(path) => Some((path.as_str(), std::fs::read_to_string(path)?)),
        None => None,
    };
    let schema = soulgen_world::config::schema();
    Ok(match (&args.preset, &file) {
        (Some(preset), file) => {
            schema.resolve(preset, file.as_ref().map(|(p, t)| (*p, t.as_str())))?
        }
        (None, Some((path, text))) => schema.load(path, text)?,
        (None, None) => soulgen_config::Config::default(),
    })
}

/// The `trees` command: the tree gallery; returns the folder written.
fn render_trees(args: &Args, threads: usize) -> Result<String, Error> {
    let trees = config(args)?.section::<soulgen_world::flora::TreesConfig>()?;
    let dir = PathBuf::from(args.out.as_deref().unwrap_or("."));
    trees::render(
        &trees,
        args.seed.unwrap_or(0),
        args.zoom.unwrap_or(6),
        threads,
        &dir,
    )?;
    Ok(dir.display().to_string())
}

/// The wonders of `--config` on `model` of seed `seed`.
fn wonders(
    args: &Args,
    model: &std::sync::Arc<soulgen_world::model::Model>,
    seed: i64,
) -> Result<soulgen_world::wonders::Wonders, Error> {
    let config = config(args)?;
    let siting = soulgen_world::wonders::Siting::new(
        &config.section::<soulgen_world::wonders::WondersConfig>()?,
        &config.section::<soulgen_world::fantasy::FantasyConfig>()?,
        soulgen_core::seed::WorldSeed::new(seed),
    )
    .with_shaped(model.shaped().cloned());
    Ok(soulgen_world::wonders::Wonders::on(
        std::sync::Arc::new(siting),
        model.clone(),
    ))
}

/// The world model of `--seed` and `--config`, and the seed.
fn model(args: &Args) -> Result<(soulgen_world::model::Model, i64), Error> {
    let config = config(args)?;
    let seed = args.seed.unwrap_or(0);
    let model =
        soulgen_world::model::Model::new(&config, soulgen_core::seed::WorldSeed::new(seed))?;
    Ok((model, seed))
}

/// The `spawn` command: prints where the spawn search starts and the fields there.
fn spawn(args: &Args) -> Result<(), Error> {
    let started = Instant::now();
    let (model, seed) = model(args)?;
    let model = std::sync::Arc::new(model);
    let wonders = wonders(args, &model, seed)?;
    let rules = config(args)?.section::<soulgen_world::spawn::SpawnConfig>()?;
    let wonders = wonders.any().then_some(&wonders);
    let plan = soulgen_world::cave_plan(&config(args)?, soulgen_core::seed::WorldSeed::new(seed))?;
    let caves = plan
        .any()
        .then(|| soulgen_world::caves::Caves::on(std::sync::Arc::new(plan), model.clone()));
    let woods = soulgen_world::flora::build(
        &config(args)?.section()?,
        soulgen_core::seed::WorldSeed::new(seed),
        &soulgen_core::headless::Names::default(),
        None,
        None,
    )?
    .map(|(_, woods)| woods);
    let Some([x, y, z]) = soulgen_world::spawn::find(
        model.as_ref(),
        &rules,
        wonders,
        caves.as_ref(),
        woods.as_ref(),
    ) else {
        println!("seed {seed}: no fitting land within the search; the server searches around 0, 0");
        return Ok(());
    };
    let c = soulgen_core::field::WorldModel::column(model.as_ref(), x, z);
    println!(
        "seed {seed}: spawn {x} {y} {z} ({:.0} blocks from 0, 0; temperature {:.2}, humidity {:.2}, \
         landform {}) in {:.2} s",
        f64::from(x).hypot(f64::from(z)),
        c.climate.temperature,
        c.climate.humidity,
        soulgen_core::field::WorldModel::landform_name(model.as_ref(), c.landform).unwrap_or("?"),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// The biome table of `--vanilla` and `--dimension`, if `--vanilla` is given.
fn table(args: &Args) -> Result<Option<table::BiomeTable>, Error> {
    let dimension = args.dimension.as_deref().unwrap_or("overworld");
    args.vanilla
        .as_deref()
        .map(|dir| table::BiomeTable::load(Path::new(dir), dimension))
        .transpose()
}

/// The top of the Overworld's volume (exclusive), as `soulgen-coverage` counts it.
const VOLUME_TOP: i32 = 320;

/// The `census` command: returns where the report went.
fn census(args: &Args, threads: usize) -> Result<String, Error> {
    let (model, seed) = model(args)?;
    let table = table(args)?.ok_or("census needs --vanilla DIR (scripts/vanilla-data.sh)")?;
    let area = args
        .area()?
        .unwrap_or_else(|| Area::centered((0, 0), (32768, 32768)));
    let step = args
        .scale
        .unwrap_or_else(|| area.width.max(area.depth).div_ceil(2048))
        .max(1);
    let grid = soulgen_core::field::Grid {
        x0: area.x0,
        z0: area.z0,
        width: area.width.div_ceil(step) as usize,
        depth: area.depth.div_ceil(step) as usize,
        step: i32::try_from(step)?,
    };
    let config = args.config.as_deref().unwrap_or("defaults");
    let heading = format!(
        "# Biome census\n\nSeed {seed}, configuration {config}, dimension {}; X {}..{}, Z {}..{}, \
         one column every {step} blocks ({} columns). Distances are from the inner half of the \
         area.\n",
        args.dimension.as_deref().unwrap_or("overworld"),
        area.x0,
        area.x1(),
        area.z0,
        area.z1(),
        grid.width * grid.depth,
    );
    let request = census::Request {
        grid,
        threads,
        table: &table,
        heading,
    };
    let mut report = census::run(&model, &request);
    // The volume pass samples every 4 blocks in Y: a grid 4 times coarser keeps it as fast.
    let coarse = soulgen_core::field::Grid {
        width: grid.width.div_ceil(4),
        depth: grid.depth.div_ceil(4),
        step: grid.step * 4,
        ..grid
    };
    let baseline = std::fs::read_to_string("data/vanilla/baseline.toml").ok();
    report.push_str(&volume::run(
        &model,
        coarse,
        &table,
        (soulgen_world::model::MIN_Y, VOLUME_TOP),
        baseline.as_deref(),
        threads,
    ));
    if let Some(path) = &args.out {
        std::fs::write(path, report)?;
        Ok(path.clone())
    } else {
        print!("{report}");
        Ok("the census".to_owned())
    }
}

/// The `pacing` command: returns where the report went.
fn pacing(args: &Args, threads: usize) -> Result<String, Error> {
    let config = config(args)?;
    let nature = config.section::<soulgen_world::nature::NatureConfig>()?;
    let area = args
        .area()?
        .unwrap_or_else(|| Area::centered((0, 0), (24000, 24000)));
    let seeds = match (&args.seeds, args.seed) {
        (Some(seeds), _) => seeds.clone(),
        (None, Some(seed)) => vec![seed],
        (None, None) => vec![1, 2],
    };
    let walks = args.walks.unwrap_or(400);
    let mut censuses = Vec::new();
    for &seed in &seeds {
        let world_seed = soulgen_core::seed::WorldSeed::new(seed);
        let model = std::sync::Arc::new(soulgen_world::model::Model::new(&config, world_seed)?);
        let wonders = std::sync::Arc::new(wonders(args, &model, seed)?);
        let mut sites =
            soulgen_world::nature::Sites::new(&nature, world_seed.derive("nature"), model.clone());
        let mut sights: Vec<&dyn pacing::Sights> = Vec::new();
        if wonders.any() {
            sites = sites.keeping_off(wonders.clone());
            sights.push(wonders.as_ref());
        }
        if nature.enabled && sites.any() {
            sights.push(&sites);
        }
        let request = pacing::Request {
            seed,
            start: [
                area.x0,
                area.z0,
                i32::try_from(area.width)?,
                i32::try_from(area.depth)?,
            ],
            walks,
            threads,
            sights: &sights,
        };
        censuses.push((seed, pacing::run(model.as_ref(), &request)));
    }
    let heading = format!(
        "# Pacing census\n\nConfiguration {}{}; {walks} random straight walks per seed starting on \
         land in X {}..{}, Z {}..{}, up to 3 km each or until the sea. A walker meets what lies \
         within 32 blocks of the path; the same kind within 96 blocks counts once.\n",
        args.preset.as_deref().unwrap_or("default"),
        args.config
            .as_deref()
            .map(|c| format!(" + {c}"))
            .unwrap_or_default(),
        area.x0,
        area.x1(),
        area.z0,
        area.z1(),
    );
    let report = pacing::report(&heading, &mut censuses);
    if let Some(path) = &args.out {
        std::fs::write(path, report)?;
        Ok(path.clone())
    } else {
        print!("{report}");
        Ok("the pacing census".to_owned())
    }
}

/// The `fields` command: maps of the world model; returns the folder written.
fn render_fields(args: &Args, threads: usize) -> Result<String, Error> {
    let (model, seed) = model(args)?;
    let model = std::sync::Arc::new(model);
    let table = table(args)?;
    let area = args
        .area()?
        .unwrap_or_else(|| Area::centered((0, 0), (8192, 8192)));
    let longest = area.width.max(area.depth);
    let blocks_per_pixel = args.scale.unwrap_or_else(|| longest.div_ceil(2048)).max(1);
    let maps = fields::parse_maps(args.only.as_deref())?;
    let wonders = if maps.contains(&fields::Map::Wonders) {
        Some(wonders(args, &model, seed)?)
    } else {
        None
    };
    let caves = if maps.contains(&fields::Map::Caves) {
        let plan =
            soulgen_world::cave_plan(&config(args)?, soulgen_core::seed::WorldSeed::new(seed))?;
        Some(soulgen_world::caves::Caves::on(
            std::sync::Arc::new(plan),
            model.clone(),
        ))
    } else {
        None
    };
    let request = fields::Request {
        area,
        blocks_per_pixel,
        maps: &maps,
        threads,
        caption: format!(
            "SEED {seed}  X {}..{}  Z {}..{}  1 PX = {blocks_per_pixel} BLOCK{}",
            area.x0,
            area.x1(),
            area.z0,
            area.z1(),
            if blocks_per_pixel == 1 { "" } else { "S" }
        ),
        table: table.as_ref(),
        wonders: wonders.as_ref(),
        caves: caves.as_ref(),
    };
    let dir = PathBuf::from(args.out.as_deref().unwrap_or("."));
    fields::render(model.as_ref(), &request, &dir)?;
    if let (Some(from), Some(to)) = (args.from, args.to) {
        let cut = section::Cut {
            from,
            to,
            ymin: args.ymin,
            ymax: args.ymax,
            zoom: args.zoom.unwrap_or(1),
        };
        fields::section(model.as_ref(), cut, &dir.join("section.png"))?;
    }
    Ok(dir.display().to_string())
}
