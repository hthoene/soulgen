use std::sync::Arc;

use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::object::{Ground, LargeObject, Object, Objects};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::tree::Canvas;

use super::*;
use crate::flora::plot::{Ground as PlotGround, HEIGHT, Plot, SURFACE};
use crate::wonders::Wonder;

/// Ground as a function of the column.
type Relief = fn(i32, i32) -> f32;

/// Flat in the west, falling to the east beyond x 80.
fn slope(x: i32, _: i32) -> f32 {
    crate::as_f32(SURFACE) + 0.5 - crate::as_f32((x - 80).max(0)) / 3.0
}

/// A cone of 40 blocks around 88, 88.
fn volcano(x: i32, z: i32) -> f32 {
    let d = f64::from(x - 88).hypot(f64::from(z - 88));
    crate::to_f32(40.5 + (70.0 - d).max(0.0) * 0.6)
}

/// The model of a relief.
#[derive(Debug)]
struct Shaped(Relief);

impl WorldModel for Shaped {
    fn sea_level(&self) -> i32 {
        0
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for ([x, z], o) in positions.iter().zip(out.iter_mut()) {
            *o = ColumnSample {
                height: (self.0)(*x, *z),
                water_level: -64.0,
                ..ColumnSample::default()
            };
        }
    }
}

const SPRINGS: Wonder = Wonder {
    kind: 0,
    x: 48,
    z: 48,
    size: 48,
    radius: 30,
    seed: 3,
};

const TERRACES: Wonder = Wonder {
    kind: 1,
    x: 112,
    z: 104,
    size: 50,
    radius: 40,
    seed: 5,
};

const VOLCANO: Wonder = Wonder {
    kind: 2,
    x: 88,
    z: 88,
    size: 150,
    radius: 30,
    seed: 7,
};

/// Fixed wonders drawn by the geothermal drawings.
#[derive(Debug)]
struct Fixed(Blocks, Vec<Wonder>);

impl LargeObject for Fixed {
    fn name(&self) -> &'static str {
        "fixed"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        for w in &self.1 {
            let [x0, z0, x1, z1] = area;
            let r = w.size / 2;
            if w.x + r < x0 || w.x - r > x1 || w.z + r < z0 || w.z - r > z1 {
                continue;
            }
            match w.kind {
                0 => layout::springs(w, model, found),
                1 => layout::terraces(w, model, found),
                _ => layout::vents(w, 2.0, model, found),
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.0, object, ground, canvas);
    }
}

/// A plot of 11 × 11 chunks shaped to `relief`.
fn shaped(relief: Relief) -> Plot {
    let mut plot = Plot::bare(11, "meadow", PlotGround::Grass);
    let id = |name: &str| plot.names.block_id(name).0;
    let (air, grass, dirt, stone) = (
        id("minecraft:air"),
        id("minecraft:grass_block[snowy=false]"),
        id("minecraft:dirt"),
        id("minecraft:stone"),
    );
    for (pos, chunk) in &mut plot.chunks {
        for i in 0..256 {
            let (lx, lz) = (
                i32::try_from(i % 16).unwrap(),
                i32::try_from(i / 16).unwrap(),
            );
            let top = super::round(f64::from(relief(pos.x * 16 + lx, pos.z * 16 + lz)).floor());
            for y in 0..i32::try_from(HEIGHT).unwrap() {
                let block = match y - top {
                    1.. => air,
                    0 => grass,
                    -3..0 => dirt,
                    _ => stone,
                };
                chunk.blocks[usize::try_from(y).unwrap() * 256 + i] = block;
            }
        }
    }
    plot
}

/// The plot of `relief` with `wonders` drawn in its inner chunks, forwards or backwards.
fn drawn(relief: Relief, wonders: &[Wonder], reverse: bool) -> Plot {
    let mut plot = shaped(relief);
    let blocks = Blocks::new(&plot.names).unwrap();
    let mut kinds = crate::flora::blocks::kinds(&plot.names).unwrap();
    blocks.add_kinds(&mut kinds);
    let mut pipeline = Pipeline::default();
    pipeline.add_hook(Box::new(Objects::new(
        vec![Box::new(Fixed(blocks, wonders.to_vec()))],
        kinds,
        Arc::new(Shaped(relief)),
    )));
    let mut order = plot.inner();
    if reverse {
        order.reverse();
    }
    plot.populate(&pipeline, order);
    plot
}

/// The block at `(x, y, z)` of `plot`.
fn at(plot: &Plot, x: i32, y: i32, z: i32) -> Option<u32> {
    let chunk = plot.chunks.get(&ChunkPos {
        x: x.div_euclid(16),
        z: z.div_euclid(16),
    })?;
    let i = usize::try_from(y).ok()? * 256
        + usize::try_from(z.rem_euclid(16) * 16 + x.rem_euclid(16)).ok()?;
    chunk.blocks.get(i).copied()
}

/// How often each of `names` occurs in `plot`, and where water touches air beside or below.
fn survey(plot: &Plot, names: &[&str]) -> (Vec<usize>, Vec<[i32; 3]>) {
    let ids: Vec<u32> = names.iter().map(|n| plot.names.block_id(n).0).collect();
    let air = plot.names.block_id("minecraft:air").0;
    let wet = [
        plot.names.block_id("minecraft:water[level=0]").0,
        plot.names.block_id("minecraft:bubble_column[drag=true]").0,
    ];
    let mut counts = vec![0; ids.len()];
    let mut spills = Vec::new();
    for (pos, chunk) in &plot.chunks {
        for (i, &block) in chunk.blocks.iter().enumerate() {
            if let Some(n) = ids.iter().position(|&id| id == block) {
                counts[n] += 1;
            }
            if !wet.contains(&block) {
                continue;
            }
            let i = i32::try_from(i).unwrap();
            let (x, y, z) = (pos.x * 16 + i % 16, i / 256, pos.z * 16 + i / 16 % 16);
            let open = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)]
                .iter()
                .any(|(dx, dy, dz)| at(plot, x + dx, y + dy, z + dz) == Some(air));
            if open {
                spills.push([x, y, z]);
            }
        }
    }
    (counts, spills)
}

fn same(a: &Plot, b: &Plot) -> bool {
    a.chunks
        .values()
        .zip(b.chunks.values())
        .all(|(a, b)| a.blocks == b.blocks)
}

#[test]
fn springs_and_terraces_hold_their_water_in_any_order() {
    let wonders = [SPRINGS, TERRACES];
    let forwards = drawn(slope, &wonders, false);
    assert!(
        same(&forwards, &drawn(slope, &wonders, true)),
        "geothermal features depend on the populate order"
    );
    let (counts, spills) = survey(
        &forwards,
        &[
            "minecraft:water[level=0]",
            "minecraft:bubble_column[drag=true]",
            "minecraft:magma_block",
            "minecraft:calcite",
            "minecraft:orange_terracotta",
        ],
    );
    assert!(spills.is_empty(), "water spills at {spills:?}");
    assert!(counts[0] > 150, "{counts:?}");
    assert!(counts[1] >= 3 && counts[2] >= 3, "{counts:?}");
    assert!(counts[3] > 200 && counts[4] > 10, "{counts:?}");
    // Terraces step down the slope: water at several levels east of the flat.
    let water = forwards.names.block_id("minecraft:water[level=0]").0;
    let levels: std::collections::BTreeSet<i32> = (80..160)
        .flat_map(|x| (64..144).map(move |z| (x, z)))
        .filter_map(|(x, z)| {
            (0..SURFACE + 2)
                .rev()
                .find(|&y| at(&forwards, x, y, z) == Some(water))
        })
        .collect();
    assert!(levels.len() >= 4, "terrace levels {levels:?}");
}

#[test]
fn vents_steam_on_a_volcano_flank() {
    let forwards = drawn(volcano, &[VOLCANO], false);
    assert!(same(&forwards, &drawn(volcano, &[VOLCANO], true)));
    let (counts, spills) = survey(
        &forwards,
        &[
            "minecraft:bubble_column[drag=true]",
            "minecraft:yellow_terracotta",
        ],
    );
    assert!(spills.is_empty(), "water spills at {spills:?}");
    assert!(counts[0] >= 2 && counts[1] > 10, "{counts:?}");
}
