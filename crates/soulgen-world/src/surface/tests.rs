use std::cell::RefCell;

use soulgen_config::DEFAULT_PRESET;
use soulgen_core::block::BiomeId;
use soulgen_core::headless::OwnedChunk;

use super::*;

/// Block names to ids in the order they are first asked for (air is 0).
#[derive(Debug, Default)]
struct Names(RefCell<Vec<String>>);

impl Names {
    fn id(&self, name: &str) -> u32 {
        let mut names = self.0.borrow_mut();
        if names.is_empty() {
            names.push("minecraft:air".to_owned());
        }
        let i = names.iter().position(|n| n == name).unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        });
        u32::try_from(i).unwrap()
    }
}

impl Resolver for Names {
    fn block(&self, state: &str) -> soulgen_core::Result<BlockId> {
        Ok(BlockId(self.id(state)))
    }

    fn biome(&self, _: &str) -> soulgen_core::Result<BiomeId> {
        Ok(BiomeId(0))
    }
}

const MIN_Y: i32 = -64;
const HEIGHT: u32 = 384;

fn hook(names: &Names) -> SurfaceHook {
    let config = crate::config::schema()
        .resolve(DEFAULT_PRESET, None)
        .unwrap();
    let model = Arc::new(Model::new(&config, WorldSeed::new(7)).unwrap());
    SurfaceHook::new(
        &model,
        ColumnOwner::unique(),
        SurfaceConfig::default(),
        WorldSeed::new(7),
        names,
        None,
    )
    .unwrap()
}

/// A chunk of stone under 3 blocks of dirt and grass at `top(x, z)`, water up to `water`.
fn chunk(
    names: &Names,
    pos: ChunkPos,
    top: impl Fn(usize, usize) -> i32,
    water: i32,
) -> OwnedChunk {
    let mut chunk = OwnedChunk::new(pos, MIN_Y, HEIGHT, 0, 0);
    let (stone, dirt, grass, liquid) = (
        names.id("minecraft:stone"),
        names.id("minecraft:dirt"),
        names.id("minecraft:grass_block"),
        names.id("minecraft:water"),
    );
    let mut data = chunk.data();
    for z in 0..16 {
        for x in 0..16 {
            let t = top(x, z);
            for y in MIN_Y..=t.max(water) {
                let block = match y {
                    y if y > t => liquid,
                    y if y == t => grass,
                    y if y > t - 4 => dirt,
                    _ => stone,
                };
                data.set(x, y, z, BlockId(block));
            }
        }
    }
    chunk
}

fn block(chunk: &mut OwnedChunk, x: usize, y: i32, z: usize) -> u32 {
    chunk.data().get(x, y, z).unwrap().0
}

/// A steep slope high inland shows rock down its exposed side; flat ground beside it keeps
/// its grass.
#[test]
fn steep_slopes_show_rock_and_flat_ground_keeps_grass() {
    let names = Names::default();
    let hook = hook(&names);
    let top = |x: usize, _: usize| if x < 8 { 150 + 2 * to_i32(x) } else { 166 };
    let mut chunk = chunk(&names, ChunkPos { x: 40, z: -12 }, top, MIN_Y);
    hook.run(&mut chunk.data());
    let soil = [
        names.id("minecraft:grass_block"),
        names.id("minecraft:dirt"),
    ];
    for z in 0..16 {
        for x in 1..7 {
            for y in top(x, z) - 2..=top(x, z) {
                let b = block(&mut chunk, x, y, z);
                assert!(!soil.contains(&b), "soil {b} at {x} {y} {z}");
            }
        }
        for x in 10..16 {
            assert_eq!(block(&mut chunk, x, 166, z), soil[0]);
        }
    }
}

/// The ground scan finds each column's top and whether water lies on it.
#[test]
fn ground_finds_tops_under_water() {
    let names = Names::default();
    let hook = hook(&names);
    let top = |x: usize, z: usize| 50 + to_i32(x + z);
    let mut chunk = chunk(&names, ChunkPos { x: 0, z: 0 }, top, 60);
    let (tops, wet) = hook.ground(&chunk.data(), 40);
    assert_eq!((tops, wet), hook.ground(&chunk.data(), 90));
    for (k, (&t, &w)) in tops.iter().zip(&wet).enumerate() {
        let expected = top(k % 16, k / 16);
        assert_eq!(t, expected);
        assert_eq!(w, if expected < 60 { 60 } else { NONE }, "column {k}");
    }
}

/// The hook's output depends only on the chunk, whatever was generated before.
#[test]
fn output_is_deterministic() {
    let names = Names::default();
    let hook = hook(&names);
    let run = |pos: ChunkPos| {
        let top = |x: usize, z: usize| 60 + to_i32(x * x / 4 + z / 2);
        let mut chunk = chunk(&names, pos, top, 62);
        hook.run(&mut chunk.data());
        chunk.blocks
    };
    let positions: Vec<ChunkPos> = (-3..3)
        .map(|i| ChunkPos {
            x: i * 7,
            z: 20 - i,
        })
        .collect();
    let expected: Vec<_> = positions.iter().map(|&p| run(p)).collect();
    for (p, e) in positions.iter().zip(&expected).rev() {
        assert_eq!(&run(*p), e);
    }
}

#[test]
fn options_have_defaults_and_ranges() {
    let schema = crate::config::schema();
    let config = schema.resolve(DEFAULT_PRESET, None).unwrap();
    assert_eq!(
        config.section::<SurfaceConfig>().unwrap(),
        SurfaceConfig::default()
    );
    let steep = schema.resolve(
        DEFAULT_PRESET,
        Some(("t.toml", "[surface]\nrock_slope = 9.0\n")),
    );
    assert!(
        steep
            .unwrap_err()
            .to_string()
            .contains("surface.rock_slope")
    );
}

#[test]
fn slopes_use_central_differences_inside_and_one_side_at_edges() {
    let mut tops = [0; COLUMNS];
    for (k, t) in tops.iter_mut().enumerate() {
        *t = to_i32(k % 16) * 2;
    }
    assert_eq!(slope(&tops, 5, 5), (2.0, 2));
    assert_eq!(slope(&tops, 0, 9), (2.0, 0));
    assert_eq!(slope(&tops, 15, 0), (2.0, 2));
}

/// A hook whose only patches are of `kind`, covering `cover` of the ground.
fn patch_hook(names: &Names, kind: Kind, cover: f64) -> SurfaceHook {
    let mut config = PatchesConfig::default();
    for (k, options) in [
        (Kind::Meadow, &mut config.meadows),
        (Kind::Heath, &mut config.heath),
        (Kind::Moss, &mut config.moss),
        (Kind::Reeds, &mut config.reeds),
        (Kind::Alpine, &mut config.alpine),
        (Kind::Salt, &mut config.salt_flats),
        (Kind::Snow, &mut config.snow),
        (Kind::Pool, &mut config.pools),
    ] {
        options.enabled = k == kind;
        options.cover = cover;
    }
    let patches = Patches::new(&config, WorldSeed::new(7), names, 63).unwrap();
    let model = Arc::new(
        Model::new(
            &crate::config::schema()
                .resolve(DEFAULT_PRESET, None)
                .unwrap(),
            WorldSeed::new(7),
        )
        .unwrap(),
    );
    SurfaceHook::new(
        &model,
        ColumnOwner::unique(),
        SurfaceConfig::default(),
        WorldSeed::new(7),
        names,
        patches.map(Arc::new),
    )
    .unwrap()
}

/// Whether the water at `(x, y, z)` stays: inside the chunk, with solid ground below and
/// around it.
fn enclosed_water(chunk: &mut OwnedChunk, air: u32, x: usize, y: i32, z: usize) -> bool {
    (1..15).contains(&x)
        && (1..15).contains(&z)
        && block(chunk, x, y - 1, z) != air
        && [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
            .iter()
            .all(|&(nx, nz)| block(chunk, nx, y, nz) != air)
}

/// Snow patches cover soil with snow and put frozen ponds only where their water stays: inside
/// the chunk, with solid ground below and around it.
#[test]
fn snow_patches_keep_pond_water_enclosed() {
    let names = Names::default();
    let hook = patch_hook(&names, Kind::Snow, 0.9);
    let (water, ice, snow, air) = (
        names.id("minecraft:water"),
        names.id("minecraft:ice"),
        names.id("minecraft:snow_block"),
        names.id("minecraft:air"),
    );
    let mut counts = [0; 2];
    for i in 0..16 {
        let mut chunk = chunk(&names, ChunkPos { x: 300 + i, z: 90 }, |_, _| 120, MIN_Y);
        hook.run(&mut chunk.data());
        for z in 0..16 {
            for x in 0..16 {
                let top = block(&mut chunk, x, 120, z);
                counts[0] += usize::from(top == snow);
                if block(&mut chunk, x, 119, z) != water {
                    continue;
                }
                counts[1] += 1;
                assert_eq!(top, ice);
                assert!(enclosed_water(&mut chunk, air, x, 119, z));
            }
        }
    }
    assert!(
        counts[0] > 1000 && counts[1] > 0,
        "snow, pond water: {counts:?}"
    );
}

/// Pools hold enclosed water on beds of clay, or of sand on sandstone (the water-side blocks
/// Vanilla's disks give the biomes they lie in).
#[test]
fn pools_keep_water_enclosed_on_clay_or_sand() {
    let names = Names::default();
    let hook = patch_hook(&names, Kind::Pool, 0.9);
    let (water, clay, sand, sandstone, air) = (
        names.id("minecraft:water"),
        names.id("minecraft:clay"),
        names.id("minecraft:sand"),
        names.id("minecraft:sandstone"),
        names.id("minecraft:air"),
    );
    let mut beds = [0; 2];
    for i in 0..16 {
        let mut chunk = chunk(&names, ChunkPos { x: 300 + i, z: 90 }, |_, _| 120, MIN_Y);
        hook.run(&mut chunk.data());
        for z in 0..16 {
            for x in 0..16 {
                if block(&mut chunk, x, 120, z) != water {
                    continue;
                }
                assert!(enclosed_water(&mut chunk, air, x, 120, z));
                match block(&mut chunk, x, 119, z) {
                    b if b == clay => beds[0] += 1,
                    b if b == sand => {
                        assert_eq!(block(&mut chunk, x, 118, z), sandstone);
                        beds[1] += 1;
                    }
                    b => panic!("pool bed {b}"),
                }
            }
        }
    }
    assert!(beds[0] > 0 && beds[1] > 0, "clay, sand: {beds:?}");
}

/// Badlands terracotta gets red sand on flats and in washes, about the share asked for; a
/// cliff keeps its terracotta bands.
#[test]
fn badlands_flats_get_red_sand_and_cliffs_keep_terracotta() {
    let names = Names::default();
    let hook = hook(&names);
    let (terracotta, red_sand) = (
        names.id("minecraft:orange_terracotta"),
        names.id("minecraft:red_sand"),
    );
    let mut counts = [0_u32; 2];
    for i in 0..64 {
        let flat = i % 2 == 0;
        let top = |x: usize, _: usize| if flat { 120 } else { 100 + 3 * to_i32(x) };
        let mut chunk = chunk(
            &names,
            ChunkPos {
                x: 3 * i,
                z: 50 - 5 * i,
            },
            top,
            MIN_Y,
        );
        for z in 0..16 {
            for x in 0..16 {
                chunk.data().set(x, top(x, z), z, BlockId(terracotta));
            }
        }
        hook.run(&mut chunk.data());
        for z in 0..16 {
            for x in 1..15 {
                let b = block(&mut chunk, x, top(x, z), z);
                assert!(b == terracotta || b == red_sand && flat, "{b} at {x} {z}");
                counts[0] += u32::from(b == red_sand);
                counts[1] += u32::from(flat);
            }
        }
    }
    let share = f64::from(counts[0]) / f64::from(counts[1]);
    assert!((0.2..0.5).contains(&share), "red sand on {share} of flats");
}

/// A flooded ravine in low land by the coast closes: no water at the sea's level shows in dry
/// land, and the closed ground is the soil beside it on rock. The rift behind the beach of the
/// test server's world (seed `soulgen`) that looked like a river ending in the sand.
#[test]
fn flooded_rifts_by_the_coast_close() {
    let names = Names::default();
    let config = crate::config::schema()
        .resolve(DEFAULT_PRESET, None)
        .unwrap();
    let model = Arc::new(Model::new(&config, WorldSeed::new(-2_022_051_715)).unwrap());
    let hook = SurfaceHook::new(
        &model,
        ColumnOwner::unique(),
        SurfaceConfig::default(),
        WorldSeed::new(7),
        &names,
        None,
    )
    .unwrap();
    let rift = |x: usize| (6..9).contains(&x);
    let top = |x: usize, _: usize| if rift(x) { 52 } else { 63 };
    let mut chunk = chunk(&names, ChunkPos { x: 84, z: -336 }, top, 62);
    let mut data = chunk.data();
    hook.run(&mut data);
    let water = names.id("minecraft:water");
    for z in 0..16 {
        for x in (0..16).filter(|&x| rift(x)) {
            assert_ne!(block(&mut chunk, x, 62, z), water, "open water at {x} {z}");
            assert_ne!(block(&mut chunk, x, 63, z), names.id("minecraft:air"));
            assert_eq!(block(&mut chunk, x, 58, z), names.id("minecraft:stone"));
            assert_eq!(block(&mut chunk, x, 57, z), water, "the rift stays below");
        }
    }
}
