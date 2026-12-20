//! Command line parsing: `<command> <world> [--option value]...`.

use crate::maps::Which;
use crate::world::Area;

#[derive(Debug, Default)]
pub(crate) struct Args {
    pub(crate) command: String,
    pub(crate) world: String,
    area: Option<(i32, i32, i32, i32)>,
    center: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    pub(crate) from: Option<(i32, i32)>,
    pub(crate) to: Option<(i32, i32)>,
    pub(crate) scale: Option<u32>,
    pub(crate) zoom: Option<usize>,
    pub(crate) ymin: Option<i32>,
    pub(crate) ymax: Option<i32>,
    pub(crate) rotate: Option<u8>,
    pub(crate) threads: Option<usize>,
    pub(crate) out: Option<String>,
    pub(crate) seed: Option<i64>,
    pub(crate) config: Option<String>,
    pub(crate) only: Option<String>,
    pub(crate) vanilla: Option<String>,
    pub(crate) dimension: Option<String>,
    pub(crate) preset: Option<String>,
    pub(crate) seeds: Option<Vec<i64>>,
    pub(crate) walks: Option<usize>,
    /// Further worlds after the first (`caves`).
    pub(crate) more: Vec<String>,
    pub(crate) slices: Option<Vec<i32>>,
    /// A fixed set of areas (`caves`).
    pub(crate) set: Option<String>,
    /// The level seed of the worlds, as in `server.properties` (`caves --set`).
    pub(crate) level_seed: Option<String>,
}

type Error = Box<dyn std::error::Error>;

impl Args {
    pub(crate) fn parse(raw: &[String]) -> Result<Self, Error> {
        let mut args = Args::default();
        let mut positional = Vec::new();
        let mut it = raw.iter();
        while let Some(arg) = it.next() {
            let Some(flag) = arg.strip_prefix("--") else {
                positional.push(arg.clone());
                continue;
            };
            let value = it.next().ok_or_else(|| format!("--{flag} needs a value"))?;
            match flag {
                "area" => {
                    let v = numbers::<i32>(value, 4, flag)?;
                    args.area = Some((v[0], v[1], v[2], v[3]));
                }
                "center" => args.center = Some(pair(value, flag)?),
                "size" => {
                    let v = numbers::<u32>(value, 0, flag)?;
                    args.size = match v[..] {
                        [n] => Some((n, n)),
                        [w, d] => Some((w, d)),
                        _ => return Err("--size takes N or W,D".into()),
                    };
                }
                "from" => args.from = Some(pair(value, flag)?),
                "to" => args.to = Some(pair(value, flag)?),
                "scale" => args.scale = Some(one(value, flag)?),
                "zoom" => args.zoom = Some(one(value, flag)?),
                "ymin" => args.ymin = Some(one(value, flag)?),
                "ymax" => args.ymax = Some(one(value, flag)?),
                "rotate" => args.rotate = Some(one(value, flag)?),
                "threads" => args.threads = Some(one(value, flag)?),
                "out" => args.out = Some(value.clone()),
                "only" => args.only = Some(value.clone()),
                "seed" => args.seed = Some(one(value, flag)?),
                "config" => args.config = Some(value.clone()),
                "vanilla" => args.vanilla = Some(value.clone()),
                "dimension" => args.dimension = Some(value.clone()),
                "preset" => args.preset = Some(value.clone()),
                "seeds" => args.seeds = Some(numbers(value, 0, flag)?),
                "walks" => args.walks = Some(one(value, flag)?),
                "slice" => args.slices = Some(numbers(value, 0, flag)?),
                "set" => args.set = Some(value.clone()),
                "level-seed" => args.level_seed = Some(value.clone()),
                _ => return Err(format!("unknown option --{flag}").into()),
            }
        }
        // These draw from the generator, not from a world folder.
        if positional.first().is_some_and(|c| {
            matches!(
                c.as_str(),
                "fields" | "census" | "pacing" | "trees" | "spawn"
            )
        }) {
            positional.push(String::new());
        }
        if positional.first().is_some_and(|c| c == "caves") && positional.len() > 2 {
            args.more = positional.split_off(2);
        }
        let [command, world] =
            <[String; 2]>::try_from(positional).map_err(|_| "expected <command> <world>")?;
        (args.command, args.world) = (command, world);
        Ok(args)
    }

    /// The area from `--area` or `--center`/`--size`, `None` if neither was given.
    pub(crate) fn area(&self) -> Result<Option<Area>, Error> {
        if let Some((x0, z0, x1, z1)) = self.area {
            let (w, d) = ((x1 - x0).unsigned_abs(), (z1 - z0).unsigned_abs());
            if w == 0 || d == 0 {
                return Err("--area is empty".into());
            }
            return Ok(Some(Area {
                x0: x0.min(x1),
                z0: z0.min(z1),
                width: w,
                depth: d,
            }));
        }
        if self.center.is_none() && self.size.is_none() {
            return Ok(None);
        }
        let size = self.size.unwrap_or((256, 256));
        if size.0 == 0 || size.1 == 0 {
            return Err("--size must not be 0".into());
        }
        Ok(Some(Area::centered(self.center.unwrap_or((0, 0)), size)))
    }

    /// `--size`, or `default`.
    pub(crate) fn size_or(&self, default: (u32, u32)) -> (u32, u32) {
        self.size.unwrap_or(default)
    }

    /// The maps chosen with `--only` (all by default).
    pub(crate) fn only(&self) -> Result<Which, Error> {
        let Some(only) = &self.only else {
            return Ok(Which {
                surface: true,
                biomes: true,
                height: true,
            });
        };
        let mut which = Which {
            surface: false,
            biomes: false,
            height: false,
        };
        for name in only.split(',') {
            match name.trim() {
                "surface" => which.surface = true,
                "biomes" => which.biomes = true,
                "height" => which.height = true,
                other => {
                    return Err(format!("unknown map {other} (surface, biomes, height)").into());
                }
            }
        }
        Ok(which)
    }
}

fn one<T: std::str::FromStr>(value: &str, flag: &str) -> Result<T, Error> {
    value
        .trim()
        .parse()
        .map_err(|_| format!("--{flag}: not a valid number: {value}").into())
}

fn numbers<T: std::str::FromStr>(value: &str, count: usize, flag: &str) -> Result<Vec<T>, Error> {
    let v = value
        .split(',')
        .map(|p| one(p, flag))
        .collect::<Result<Vec<T>, _>>()?;
    if count != 0 && v.len() != count {
        return Err(format!("--{flag} takes {count} comma-separated numbers").into());
    }
    Ok(v)
}

fn pair(value: &str, flag: &str) -> Result<(i32, i32), Error> {
    let v = numbers::<i32>(value, 2, flag)?;
    Ok((v[0], v[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Args {
        Args::parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn area_from_corners_or_center() {
        let a = parse("maps w --area 100,-50,-100,50")
            .area()
            .unwrap()
            .unwrap();
        assert_eq!((a.x0, a.z0, a.width, a.depth), (-100, -50, 200, 100));
        let a = parse("iso w --center 10,20 --size 64")
            .area()
            .unwrap()
            .unwrap();
        assert_eq!((a.x0, a.z0, a.width, a.depth), (-22, -12, 64, 64));
        assert!(parse("maps w").area().unwrap().is_none());
        let f = parse("fields --seed -5 --center 0,0 --size 64");
        assert_eq!((f.command.as_str(), f.seed), ("fields", Some(-5)));
        let c = parse("caves a b@1,2 c --slice -40,0");
        assert_eq!((c.world.as_str(), c.more.len()), ("a", 2));
        assert_eq!(c.slices, Some(vec![-40, 0]));
    }
}
