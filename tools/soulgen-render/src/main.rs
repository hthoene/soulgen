//! `soulgen-render`: pictures of Anvil worlds (Vanilla or SoulGen) for judging terrain.
//!
//! ```text
//! soulgen-render maps    <world> [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] [--only surface,biomes,height] [--out DIR]
//! soulgen-render section <world> --from X,Z --to X,Z [--ymin Y] [--ymax Y] [--zoom N] [--out FILE]
//! soulgen-render iso     <world> [--center X,Z] [--size W[,D]] [--zoom N] [--rotate 0-3] [--ymin Y] [--ymax Y] [--out FILE]
//! soulgen-render fields  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] [--only MAPS] [--from X,Z --to X,Z] [--out DIR]
//! ```
#![forbid(unsafe_code)]

mod args;
mod biome;
mod canvas;
mod column;
mod fields;
mod font;
mod iso;
mod maps;
mod material;
mod section;
mod world;

use std::path::PathBuf;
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
  soulgen-render fields  [--seed N] [--config FILE] [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]]
                         [--scale N] [--only MAPS] [--from X,Z --to X,Z [--zoom N]] [--out DIR]
      Maps of SoulGen's world model, no server or world needed: DIR/<map>.png. MAPS: height,
      water, landform, climate (= temperature, humidity, continentalness, erosion, ridges) or
      any field (river, water_level, ...); default height,water,temperature,humidity,landform.
      Default seed 0, configuration the defaults, area 8192 blocks around 0,0, scale fits into
      2048 pixels. With --from and --to also DIR/section.png: a cut through the model's ground
      and water along that line (default zoom 1 pixel per block).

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
    if args.command == "fields" {
        let out = render_fields(&args, threads)?;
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

/// The `fields` command: maps of the world model; returns the folder written.
fn render_fields(args: &Args, threads: usize) -> Result<String, Box<dyn std::error::Error>> {
    let config = match &args.config {
        Some(path) => {
            soulgen_world::config::schema().load(path, &std::fs::read_to_string(path)?)?
        }
        None => soulgen_config::Config::default(),
    };
    let seed = args.seed.unwrap_or(0);
    let model =
        soulgen_world::model::Model::new(&config, soulgen_core::seed::WorldSeed::new(seed))?;
    let area = args
        .area()?
        .unwrap_or_else(|| Area::centered((0, 0), (8192, 8192)));
    let longest = area.width.max(area.depth);
    let blocks_per_pixel = args.scale.unwrap_or_else(|| longest.div_ceil(2048)).max(1);
    let maps = fields::parse_maps(args.only.as_deref())?;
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
    };
    let dir = PathBuf::from(args.out.as_deref().unwrap_or("."));
    fields::render(&model, &request, &dir)?;
    if let (Some(from), Some(to)) = (args.from, args.to) {
        let cut = section::Cut {
            from,
            to,
            ymin: args.ymin,
            ymax: args.ymax,
            zoom: args.zoom.unwrap_or(1),
        };
        fields::section(&model, cut, &dir.join("section.png"))?;
    }
    Ok(dir.display().to_string())
}
