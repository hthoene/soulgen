use std::sync::Arc;

use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::object::{Ground, LargeObject, Object, Objects, top_block};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::tree::Canvas;

use super::super::plot::{Ground as PlotGround, Plot, SURFACE};
use super::super::shape::f;
use super::*;
use crate::wonders::Wonder;

/// Flat land at the plots' surface.
#[derive(Debug)]
struct Flat;

impl WorldModel for Flat {
    fn sea_level(&self) -> i32 {
        0
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for (_, o) in positions.iter().zip(out.iter_mut()) {
            *o = ColumnSample {
                height: crate::as_f32(SURFACE) + 0.5,
                ..ColumnSample::default()
            };
        }
    }
}

/// Land falling one block per block eastwards around the giant oak, flat beyond.
#[derive(Debug)]
struct Slope;

/// The height of [`Slope`] at `x`.
fn slope_height(x: i32) -> f32 {
    crate::as_f32(SURFACE) + 0.5 + crate::as_f32((OAK.x - x).clamp(-40, 40))
}

impl WorldModel for Slope {
    fn sea_level(&self) -> i32 {
        0
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for ([x, _], o) in positions.iter().zip(out.iter_mut()) {
            *o = ColumnSample {
                height: slope_height(*x),
                ..ColumnSample::default()
            };
        }
    }
}

/// The giants of `wonders` (a giant oak and a mushroom forest) on the ground of `model`.
#[derive(Debug)]
struct Fixed(Blocks, Arc<dyn WorldModel>, &'static [Wonder]);

const OAK: Wonder = Wonder {
    kind: 0,
    x: 40,
    z: 40,
    size: 40,
    radius: 26,
    seed: 11,
};

const FOREST: Wonder = Wonder {
    kind: 0,
    x: 88,
    z: 88,
    size: 92,
    radius: 50,
    seed: 12,
};

impl LargeObject for Fixed {
    fn name(&self) -> &'static str {
        "fixed"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        for &w in self.2 {
            if !extent((w.x, w.z), w.radius, (0, 0)).overlaps(area) {
                continue;
            }
            if w.seed == OAK.seed {
                tree::objects(&w, false, model, found);
            } else {
                mushroom::objects(&w, area, model, found);
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.0, self.1.as_ref(), object, (ground, canvas));
    }
}

/// A plot with the giants of `wonders` grown on the ground of `model` in its inner chunks in
/// `order`, its ground shaped to [`Slope`] if `sloped`.
fn plot(
    model: Arc<dyn WorldModel>,
    wonders: &'static [Wonder],
    (reverse, sloped): (bool, bool),
) -> Plot {
    let mut plot = Plot::bare(9, "forest", PlotGround::Grass);
    if sloped {
        shape(&mut plot);
    }
    let blocks = Blocks::new(&plot.names).unwrap();
    let mut kinds = blocks::kinds(&plot.names).unwrap();
    blocks.add_kinds(&mut kinds);
    let mut pipeline = Pipeline::default();
    pipeline.add_hook(Box::new(Objects::new(
        vec![Box::new(Fixed(blocks, model.clone(), wonders))],
        kinds,
        model,
    )));
    let mut order = plot.inner();
    if reverse {
        order.reverse();
    }
    plot.populate(&pipeline, order);
    plot
}

/// The plot's blocks after populating its inner chunks in `order`.
fn grown(reverse: bool) -> (Plot, Vec<u32>) {
    let plot = plot(Arc::new(Flat), &[OAK, FOREST], (reverse, false));
    let all = plot
        .chunks
        .values()
        .flat_map(|c| c.blocks.iter().copied())
        .collect();
    (plot, all)
}

#[test]
fn giants_meet_across_chunks_in_any_order() {
    let (plot, forwards) = grown(false);
    let (_, backwards) = grown(true);
    assert!(forwards == backwards, "giants depend on the populate order");
    let count = |name: &str| {
        let id = plot.names.block_id(name).0;
        forwards.iter().filter(|&&b| b == id).count()
    };
    assert!(count("minecraft:oak_log[axis=y]") > 500);
    assert!(count("minecraft:mushroom_stem") > 30);
    assert!(count("minecraft:mycelium[snowy=false]") > 100);
    // The root cave: air dug below the surface under the trunk.
    let chunk = &plot.chunks[&ChunkPos { x: 2, z: 2 }];
    let air = plot.names.block_id("minecraft:air").0;
    let below = usize::try_from(SURFACE - 1).unwrap() * 256 + 8 * 16 + 8;
    assert_eq!(chunk.blocks[below], air);
}

/// The root blocks of the giant oak in `plot` hanging more than `CLEARANCE` blocks above the
/// next block below them: roots arch over a little air, but never float.
fn floating_roots(plot: &Plot) -> usize {
    const CLEARANCE: usize = 3;
    let air = plot.names.block_id("minecraft:air").0;
    let woody: Vec<bool> = (0..)
        .map_while(|id| plot.names.block_name(id))
        .map(|name| name.contains("_log") || name.contains("_wood"))
        .collect();
    let mut floating = 0;
    for (pos, chunk) in &plot.chunks {
        let at = |x: i32, y: i32, z: i32| {
            let i = usize::try_from((y * 16 + z) * 16 + x).unwrap();
            chunk.blocks[i]
        };
        for z in 0..16 {
            for x in 0..16 {
                let (bx, bz) = (pos.x * 16 + x, pos.z * 16 + z);
                // Outside the trunk and the cave dug under it.
                if f(bx - OAK.x).hypot(f(bz - OAK.z)) < 7.0 {
                    continue;
                }
                for y in 1..SURFACE + 2 {
                    let wood = usize::try_from(at(x, y, z))
                        .ok()
                        .and_then(|i| woody.get(i))
                        .is_some_and(|&w| w);
                    if !wood || at(x, y - 1, z) != air {
                        continue;
                    }
                    let gap = (1..=y).take_while(|d| at(x, y - d, z) == air).count();
                    if gap > CLEARANCE {
                        floating += 1;
                    }
                }
            }
        }
    }
    floating
}

/// Shapes the plot's ground to [`Slope`]: grass on dirt on stone up to its top blocks.
fn shape(plot: &mut Plot) {
    let [air, grass, dirt, stone] = [
        "minecraft:air",
        "minecraft:grass_block[snowy=false]",
        "minecraft:dirt",
        "minecraft:stone",
    ]
    .map(|n| plot.names.block_id(n).0);
    for (pos, chunk) in &mut plot.chunks {
        for (i, block) in chunk.blocks.iter_mut().enumerate() {
            let y = i32::try_from(i / 256).unwrap();
            let x = pos.x * 16 + i32::try_from(i % 16).unwrap();
            let top = top_block(&Slope, x, 0);
            *block = match top - y {
                ..0 => air,
                0 => grass,
                1..=3 => dirt,
                _ => stone,
            };
        }
    }
}

#[test]
fn roots_creep_down_slopes_without_floating() {
    let flat = plot(Arc::new(Flat), &[OAK], (false, false));
    assert_eq!(floating_roots(&flat), 0, "roots float on flat ground");
    let slope = plot(Arc::new(Slope), &[OAK], (false, true));
    assert_eq!(floating_roots(&slope), 0, "roots float on a slope");
    let backwards = plot(Arc::new(Slope), &[OAK], (true, true));
    let blocks = |p: &Plot| {
        p.chunks
            .values()
            .flat_map(|c| c.blocks.clone())
            .collect::<Vec<_>>()
    };
    assert!(
        blocks(&slope) == blocks(&backwards),
        "roots depend on the populate order"
    );
}
