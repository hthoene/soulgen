use std::collections::{BTreeMap, BTreeSet};

use soulgen_core::cave::{CaveLayer, CaveTier, Cavern, Character};
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::headless::{Names, OwnedChunk, populate};
use soulgen_core::hook::{Hook, Step};
use soulgen_core::object::Extent;
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;

use super::*;

/// Chunks along each side of the test world.
const SIZE: i32 = 12;
const MIN_Y: i32 = -64;
const HEIGHT: u32 = 176;
/// The centre of the cavern.
const CENTRE: i32 = 96;
/// How far from the centre and how high up the test world carves a cavern's air: its
/// approach ends there.
const REACH: i32 = 64;
const TOP: i32 = 30;
/// Diamond ore lies this far above the bottom at most.
const DIAMONDS: i32 = MIN_Y + 80;

/// Flat dry ground at Y 100 over a sea at 63.
#[derive(Debug)]
struct Flat;

impl WorldModel for Flat {
    fn sea_level(&self) -> i32 {
        63
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for o in out.iter_mut().take(positions.len()) {
            *o = ColumnSample {
                height: 100.5,
                water_level: 0.0,
                ..ColumnSample::default()
            };
        }
    }
}

/// The cavern of kind `name` at the middle of the test world, with its shape.
fn sited(name: &str, size: i32, y: i32) -> Sited {
    let kind = CavePlan::kind_index(name).unwrap();
    let cavern = Cavern {
        kind,
        tier: CaveTier::Highlight,
        x: CENTRE,
        y,
        z: CENTRE,
        size,
        radius: size / 2,
        half_height: size / 4,
        angle: 0.0,
        layer: CaveLayer::Deep,
        character: Character::Volcanic,
        seed: 0x5eed_0004,
    };
    // The first seed it finds room for.
    (0..20)
        .find_map(|k| {
            let cavern = Cavern {
                seed: cavern.seed + k,
                ..cavern
            };
            let shape = CavePlan::kind(kind).unwrap().build(&cavern, &Flat)?;
            Some(Sited { cavern, shape })
        })
        .unwrap()
}

/// A test world: deepslate with the air of `sited` carved, glow lichen on every floor and moss
/// on some, a few blocks of water and exposed diamond ore here and there.
struct World {
    names: Names,
    chunks: BTreeMap<ChunkPos, OwnedChunk>,
}

impl World {
    fn new(sited: &Sited) -> Self {
        let names = Names::default();
        let id = |s: &str| names.block_id(s).0;
        let (rock, air) = (id("minecraft:deepslate[axis=y]"), id("minecraft:air"));
        let lichen = id(
            "minecraft:glow_lichen[down=true,east=false,north=false,south=false,up=false,\
             waterlogged=false,west=false]",
        );
        let moss = id("minecraft:moss_block");
        let diamond = id("minecraft:deepslate_diamond_ore");
        let mut chunks = BTreeMap::new();
        let [bx0, by0, bz0, bx1, by1, bz1] = sited.shape.bounds();
        for cz in 0..SIZE {
            for cx in 0..SIZE {
                let pos = ChunkPos { x: cx, z: cz };
                let mut chunk = OwnedChunk::new(pos, MIN_Y, HEIGHT, rock, 0);
                for lz in 0..16 {
                    for lx in 0..16 {
                        let (x, z) = (cx * 16 + lx, cz * 16 + lz);
                        if !(bx0..=bx1).contains(&x)
                            || !(bz0..=bz1).contains(&z)
                            || (x - CENTRE).abs().max((z - CENTRE).abs()) > REACH
                        {
                            continue;
                        }
                        let mut below_air = false;
                        for y in (by0.max(MIN_Y + 1)..=by1.min(TOP)).rev() {
                            let air_here =
                                sited.shape.carve(f64::from(x), f64::from(y), f64::from(z)) < 0.0;
                            let i = block_index(lx, y, lz);
                            if air_here {
                                chunk.blocks[i] = air;
                            } else if below_air {
                                // The floor under the air above.
                                let above = i + 256;
                                chunk.blocks[above] = lichen;
                                chunk.blocks[i] = if (x + z) % 7 == 0 { moss } else { rock };
                                if (x * 3 + z) % 41 == 0 && y <= DIAMONDS {
                                    chunk.blocks[i] = diamond;
                                }
                            }
                            below_air = air_here;
                        }
                    }
                }
                chunks.insert(pos, chunk);
            }
        }
        Self { names, chunks }
    }

    fn get(&self, x: i32, y: i32, z: i32) -> Option<String> {
        let pos = ChunkPos {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        };
        let chunk = self.chunks.get(&pos)?;
        if !(MIN_Y..MIN_Y + 176).contains(&y) {
            return None;
        }
        let id = chunk.blocks[block_index(x.rem_euclid(16), y, z.rem_euclid(16))];
        self.names.block_name(id)
    }

    /// Dresses the inner chunks with `sited`, keeping out of `structures`.
    fn dress(&mut self, sited: Sited, structures: &[Extent]) {
        let mut pipeline = Pipeline::default();
        pipeline.add_hook(Box::new(Fixed {
            dresser: Dresser {
                blocks: Blocks::new(&self.names).unwrap(),
                indices: Indices {
                    crystal: CavePlan::kind_index("crystal_caverns"),
                    glow: CavePlan::kind_index("glow_caverns"),
                    steam: CavePlan::kind_index("steam_grottos"),
                    lava: CavePlan::kind_index("lava_lakes"),
                    magma: CavePlan::kind_index("magma_chambers"),
                    abyss: CavePlan::kind_index("abyss"),
                    heart: CavePlan::kind_index("crystal_heart"),
                    frozen: CavePlan::kind_index("frozen_cathedral"),
                    sea: CavePlan::kind_index("underground_sea"),
                },
                guard: true,
                seed: 7,
            },
            sited: vec![sited],
        }));
        for cz in 1..SIZE - 1 {
            for cx in 1..SIZE - 1 {
                populate(
                    &pipeline,
                    &mut self.chunks,
                    ChunkPos { x: cx, z: cz },
                    structures,
                );
            }
        }
    }

    /// Every block name inside the inner chunks, `margin` blocks in from their edge, up to
    /// a little above the carved air.
    fn each(&self, margin: i32, mut f: impl FnMut([i32; 3], &str)) {
        let (lo, hi) = (16 + margin, (SIZE - 1) * 16 - 1 - margin);
        let names: Vec<String> = (0..).map_while(|id| self.names.block_name(id)).collect();
        for z in lo..=hi {
            for x in lo..=hi {
                let Some(chunk) = self.chunks.get(&ChunkPos {
                    x: x.div_euclid(16),
                    z: z.div_euclid(16),
                }) else {
                    continue;
                };
                for y in MIN_Y..=TOP + 10 {
                    let id = chunk.blocks[block_index(x.rem_euclid(16), y, z.rem_euclid(16))];
                    let name = usize::try_from(id)
                        .ok()
                        .and_then(|i| names.get(i))
                        .map_or("", String::as_str);
                    f([x, y, z], name);
                }
            }
        }
    }
}

fn block_index(lx: i32, y: i32, lz: i32) -> usize {
    usize::try_from(((y - MIN_Y) * 16 + lz) * 16 + lx).unwrap()
}

/// The dresser on fixed caverns.
#[derive(Debug)]
struct Fixed {
    dresser: Dresser,
    sited: Vec<Sited>,
}

impl Hook for Fixed {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        self.dresser.dress(chunk, &self.sited);
    }
}

fn open(name: Option<&str>) -> bool {
    name.is_some_and(|n| {
        n.ends_with(":air") || n.contains("glow_lichen") || n.contains("cave_vines")
    })
}

fn burns(name: &str) -> bool {
    [
        "glow_lichen",
        "moss",
        "cave_vines",
        "spore_blossom",
        "azalea",
        "dripleaf",
        "vine",
    ]
    .iter()
    .any(|f| name.contains(f))
}

#[test]
fn lava_stays_in_its_basin_and_nothing_burns_near_it() {
    for (name, size, y) in [("lava_lakes", 60, -52), ("magma_chambers", 50, -40)] {
        let lake = sited(name, size, y);
        let mut world = World::new(&lake);
        world.dress(lake, &[]);
        let mut lava = Vec::new();
        world.each(2, |p, n| {
            if n.starts_with("minecraft:lava") {
                lava.push(p);
            }
        });
        assert!(lava.len() > 200, "{name}: only {} lava blocks", lava.len());
        for &[x, y, z] in &lava {
            for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]] {
                let n = world.get(x + d[0], y + d[1], z + d[2]);
                assert!(
                    !open(n.as_deref()),
                    "{name}: lava at {x} {y} {z} runs into {n:?}"
                );
            }
        }
        let lava: BTreeSet<[i32; 3]> = lava.into_iter().collect();
        world.each(lava::CLEAR + 2, |[x, y, z], n| {
            if !burns(n) {
                return;
            }
            let near = lava.iter().any(|l| {
                (l[0] - x).pow(2) + (l[1] - y).pow(2) + (l[2] - z).pow(2) <= lava::CLEAR.pow(2)
            });
            assert!(!near, "{name}: {n} at {x} {y} {z} within reach of lava");
        });
    }
}

#[test]
fn caverns_place_only_allowed_blocks_and_keep_out_of_structures() {
    const ALLOWED: [&str; 23] = [
        "air",
        "deepslate",
        "glow_lichen",
        "moss_block",
        "deepslate_diamond_ore",
        "amethyst_block",
        "calcite",
        "smooth_basalt",
        "amethyst_bud",
        "amethyst_cluster",
        "cave_vines",
        "cave_vines_plant",
        "water",
        "magma_block",
        "basalt",
        "blackstone",
        "lava",
        "obsidian",
        "tuff",
        "sea_pickle",
        "small_amethyst_bud",
        "medium_amethyst_bud",
        "large_amethyst_bud",
    ];
    for (name, sign) in [
        ("crystal_caverns", "amethyst_cluster"),
        ("glow_caverns", "cave_vines"),
        ("steam_grottos", "calcite"),
        ("lava_lakes", "lava"),
    ] {
        let cavern = sited(name, 60, -20);
        let [_, by0, bz0, ..] = cavern.shape.bounds();
        let (x, y, z) = (CENTRE + 22, by0 + 10, CENTRE.max(bz0 + 20));
        let piece = Extent {
            min: [x - 6, y, z - 6],
            max: [x + 6, y + 30, z + 6],
        };
        let mut world = World::new(&cavern);
        let mut before = BTreeMap::new();
        let near =
            |p: [i32; 3]| (0..3).all(|a| (piece.min[a] - 2..=piece.max[a] + 2).contains(&p[a]));
        world.each(0, |p, n| {
            if near(p) {
                before.insert(p, n.to_owned());
            }
        });
        world.dress(cavern, &[piece]);
        let mut seen = BTreeSet::new();
        world.each(0, |p, n| {
            let bare = n.trim_start_matches("minecraft:");
            let bare = bare.split('[').next().unwrap_or(bare);
            if !seen.contains(bare) {
                seen.insert(bare.to_owned());
            }
            if let Some(old) = near(p).then(|| before.get(&p)).flatten() {
                assert_eq!(old, n, "{name}: changed {p:?} inside a structure");
            }
        });
        for block in &seen {
            assert!(ALLOWED.contains(&block.as_str()), "{name} placed {block}");
        }
        assert!(seen.contains(sign), "{name} placed no {sign}");
    }
}

#[test]
fn caverns_hide_the_diamonds_they_lay_bare() {
    let hall = sited("crystal_caverns", 60, -40);
    let mut world = World::new(&hall);
    let mut exposed = 0;
    world.each(1, |_, n| exposed += usize::from(n.contains("diamond")));
    assert!(exposed > 0);
    world.dress(hall, &[]);
    let mut left = 0;
    world.each(1, |_, n| left += usize::from(n.contains("diamond")));
    assert_eq!(left, 0, "{left} of {exposed} exposed diamond ores left");
}

#[test]
fn steam_pools_are_closed() {
    let grotto = sited("steam_grottos", 50, -10);
    let mut world = World::new(&grotto);
    world.dress(grotto, &[]);
    let mut pools = 0;
    world.each(2, |[x, y, z], n| {
        if !n.starts_with("minecraft:water") {
            return;
        }
        pools += 1;
        for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]] {
            let near = world.get(x + d[0], y + d[1], z + d[2]);
            assert!(
                !open(near.as_deref()),
                "water at {x} {y} {z} runs into {near:?}"
            );
        }
        assert_eq!(
            world.get(x, y - 1, z).as_deref(),
            Some("minecraft:magma_block")
        );
    });
    assert!(pools > 10, "only {pools} pool blocks");
}
