use std::sync::Arc;

use soulgen_core::field::{ColumnSample, FieldSet, WorldModel};
use soulgen_core::object::{Ground, LargeObject, Object, Objects};
use soulgen_core::pipeline::Pipeline;
use soulgen_core::tree::Canvas;

use super::*;
use crate::flora::plot::{Ground as PlotGround, Plot, SURFACE};
use crate::wonders::Wonder;

/// The plots' ground: flat at their surface, or a swamp whose western half (below block X
/// `west`) lies under two blocks of water.
#[derive(Debug)]
struct Flat {
    west: Option<i32>,
}

impl WorldModel for Flat {
    fn sea_level(&self) -> i32 {
        0
    }

    fn landform_name(&self, _: u16) -> Option<&str> {
        None
    }

    fn sample(&self, positions: &[[i32; 2]], _: FieldSet, out: &mut [ColumnSample]) {
        for ([x, _], o) in positions.iter().zip(out.iter_mut()) {
            let wet = self.west.is_some_and(|west| *x < west);
            *o = ColumnSample {
                height: crate::as_f32(SURFACE - if wet { 2 } else { 0 }) + 0.5,
                water_level: if self.west.is_some() {
                    crate::as_f32(SURFACE) + 1.0
                } else {
                    0.0
                },
                ..ColumnSample::default()
            };
        }
    }
}

const FIELD: Wonder = Wonder {
    kind: 0,
    x: 64,
    z: 64,
    size: 50,
    radius: 46,
    seed: 21,
};

const GROTTO: Wonder = Wonder {
    kind: 1,
    x: 96,
    z: 112,
    size: 16,
    radius: 40,
    seed: 22,
};

const LAKE: Wonder = Wonder {
    kind: 2,
    x: 72,
    z: 72,
    size: 60,
    radius: 34,
    seed: 23,
};

/// Fixed wonders of each kind.
#[derive(Debug)]
struct Fixed(Blocks, &'static [Wonder]);

impl LargeObject for Fixed {
    fn name(&self) -> &'static str {
        "fixed"
    }

    fn objects(&self, area: [i32; 4], model: &dyn WorldModel, found: &mut dyn FnMut(Object)) {
        for w in self.1 {
            if !extent((w.x, w.z), w.radius, (0, 0)).overlaps(area) {
                continue;
            }
            match w.kind {
                0 => field::objects(w, area, model, found),
                1 => grotto::objects(w, model, found),
                _ => lake::objects(w, found),
            }
        }
    }

    fn draw(&self, object: &Object, ground: &Ground<'_>, canvas: &mut Canvas<'_, '_>) {
        draw(&self.0, object, ground, canvas);
    }
}

/// The plot's blocks after drawing `wonders` in its inner chunks, in reverse order if
/// `reverse`.
fn drawn(wonders: &'static [Wonder], ground: PlotGround, reverse: bool) -> (Plot, Vec<u32>) {
    let mut plot = Plot::bare(10, "meadow", ground);
    let blocks = Blocks::new(&plot.names).unwrap();
    let mut kinds = crate::nature::kinds(&plot.names).unwrap();
    blocks.add_kinds(&mut kinds);
    let west = (ground == PlotGround::Swamp).then_some(plot.size * 16 / 2);
    let mut pipeline = Pipeline::default();
    pipeline.add_hook(Box::new(Objects::new(
        vec![Box::new(Fixed(blocks, wonders))],
        kinds,
        Arc::new(Flat { west }),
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

/// How many of `blocks` are the state `name`.
fn count(plot: &Plot, blocks: &[u32], name: &str) -> usize {
    let id = plot.names.block_id(name).0;
    blocks.iter().filter(|&&b| b == id).count()
}

#[test]
fn fields_and_grottos_meet_across_chunks_in_any_order() {
    let (plot, forwards) = drawn(&[FIELD, GROTTO], PlotGround::Grass, false);
    let (_, backwards) = drawn(&[FIELD, GROTTO], PlotGround::Grass, true);
    assert!(
        forwards == backwards,
        "crystals depend on the populate order"
    );
    let n = |name: &str| count(&plot, &forwards, name);
    assert!(n("minecraft:amethyst_block") > 100);
    assert!(n("minecraft:calcite") > 300);
    assert!(n("minecraft:smooth_basalt") > 20);
    assert!(n("minecraft:amethyst_cluster[facing=up,waterlogged=false]") > 3);
    assert!(n("minecraft:dripstone_block") > 20);
    let drips = [
        "minecraft:pointed_dripstone[thickness=tip,vertical_direction=down,waterlogged=false]",
        "minecraft:pointed_dripstone[thickness=tip,vertical_direction=up,waterlogged=false]",
    ];
    assert!(drips.iter().map(|d| n(d)).sum::<usize>() > 3);
    assert_eq!(n("minecraft:budding_amethyst"), 0);
    // The hollow: dug below the surface at the field's middle.
    let chunk = &plot.chunks[&soulgen_core::pos::ChunkPos { x: 4, z: 4 }];
    let ground = |y: i32| chunk.blocks[usize::try_from(y).unwrap() * 256];
    let air = plot.names.block_id("minecraft:air").0;
    assert!((SURFACE - 2..=SURFACE).any(|y| ground(y) == air));
}

#[test]
fn glowing_lakes_glow_without_spilling_water() {
    let (plot, before) = drawn(&[], PlotGround::Swamp, false);
    let (_, forwards) = drawn(&[LAKE], PlotGround::Swamp, false);
    let (_, backwards) = drawn(&[LAKE], PlotGround::Swamp, true);
    assert!(forwards == backwards, "lakes depend on the populate order");
    let n = |blocks: &[u32], name: &str| count(&plot, blocks, name);
    let lichen = "minecraft:glow_lichen[down=true,east=false,north=false,south=false,up=false,\
                  waterlogged=true,west=false]";
    let pickles: usize = (1..=4)
        .map(|p| {
            n(
                &forwards,
                &format!("minecraft:sea_pickle[pickles={p},waterlogged=true]"),
            )
        })
        .sum();
    assert!(n(&forwards, lichen) > 50);
    assert!(pickles > 5);
    assert!(n(&forwards, "minecraft:shroomlight") > 0);
    // Water only turned into waterlogged blocks, never spread or removed otherwise.
    let water = "minecraft:water[level=0]";
    assert_eq!(
        n(&before, water),
        n(&forwards, water) + n(&forwards, lichen) + pickles
    );
}
