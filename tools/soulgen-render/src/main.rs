//! `soulgen-render`: pictures of Anvil worlds (Vanilla or SoulGen) for judging terrain.
//!
//! ```text
//! soulgen-render maps    <world> [--area X0,Z0,X1,Z1 | --center X,Z --size W[,D]] [--scale N] [--only surface,biomes,height] [--out DIR]
//! soulgen-render section <world> --from X,Z --to X,Z [--ymin Y] [--ymax Y] [--zoom N] [--out FILE]
//! soulgen-render iso     <world> [--center X,Z] [--size W[,D]] [--zoom N] [--rotate 0-3] [--ymin Y] [--ymax Y] [--out FILE]
//! ```
#![forbid(unsafe_code)]

mod args;
mod biome;
mod canvas;
mod column;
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
    let world = World::open(&args.world)?;
    let threads = match args.threads {
        Some(n) => n,
        None => std::thread::available_parallelism().map_or(4, std::num::NonZero::get),
    };
    let started = Instant::now();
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
