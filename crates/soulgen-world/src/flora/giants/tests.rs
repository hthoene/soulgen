use std::sync::Arc;

use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::object::{Ground, LargeObject, Object, Objects};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::pos::ChunkPos;
use soulgen_core::tree::Canvas;

use super::super::plot::{Ground as PlotGround, Plot, SURFACE};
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

/// A giant oak and a mushroom forest beside it.
#[derive(Debug)]
struct Fixed(Blocks);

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
        for w in [OAK, FOREST] {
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
        draw(&self.0, object, ground, canvas);
    }
}

/// The plot's blocks after populating its inner chunks in `order`.
fn grown(reverse: bool) -> (Plot, Vec<u32>) {
    let mut plot = Plot::bare(9, "forest", PlotGround::Grass);
    let blocks = Blocks::new(&plot.names).unwrap();
    let mut kinds = blocks::kinds(&plot.names).unwrap();
    blocks.add_kinds(&mut kinds);
    let mut pipeline = Pipeline::default();
    pipeline.add_hook(Box::new(Objects::new(
        vec![Box::new(Fixed(blocks))],
        kinds,
        Arc::new(Flat),
    )));
    let mut order = plot.inner();
    if reverse {
        order.reverse();
    }
    plot.populate(&pipeline, order);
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
