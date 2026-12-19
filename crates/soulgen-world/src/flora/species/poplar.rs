//! Poplars of the dappled forest: tall, straight trunks inside a narrow column of yellow,
//! orange or red leaves, widest a little below the middle; shelf mushrooms on the foot, leaf
//! litter around it. Many lie fallen, with shelf and brown mushrooms.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Layer, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{DIRS, Moulder, Rng, f, fallen, height, litter, round};
use super::super::{Build, Needs, SpeciesOptions, biomes};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("dappled_forest", 7.0)]),
        min_height: 11,
        max_height: 19,
        giant: 0.5,
        fallen: 0.12,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let poplar = Poplar {
        colours: [
            Wood::new(r, "poplar", "yellow_poplar")?,
            Wood::new(r, "poplar", "orange_poplar")?,
            Wood::new(r, "poplar", "red_poplar")?,
        ],
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(poplar), Needs::SOIL))
}

#[derive(Debug)]
struct Poplar {
    /// Poplar logs with yellow, orange and red leaves.
    colours: [Wood; 3],
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Poplar {
    fn name(&self) -> &'static str {
        "poplar"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        // Vanilla's mix of colours: yellow 90, orange 240, red 200.
        let draw = rng.unit() * 530.0;
        let wood = &self.colours[usize::from(draw >= 90.0) + usize::from(draw >= 330.0)];
        let (x, y, z) = (tree.x, tree.y, tree.z);
        if tree.form == Form::Fallen {
            let moulder = Moulder {
                mushrooms: 0.08,
                shelves: 0.3,
                vines: false,
            };
            let length = height(tree, 6, 12);
            fallen(c, (wood, &self.decor), tree, length, moulder, &mut rng);
            return;
        }
        let (min, max) = self.heights;
        let h = if tree.form == Form::Giant {
            max + rng.int(5, 9)
        } else {
            height(tree, min, max)
        };
        wood.trunk(c, [x, y, z], h, 1, self.dirt);
        let top = y + h - 1;
        let base = y + round(f(h) * rng.range(0.22, 0.32));
        let span = f(top + 2 - base).max(1.0);
        let mut cy = base;
        while cy <= top + 1 {
            // Widest at 40 % of the column, round at both ends.
            let t = f(cy - base) / span;
            let bulge = if t < 0.4 { t / 0.4 } else { (1.0 - t) / 0.6 };
            let rh = 1.2 + 1.4 * bulge.clamp(0.0, 1.0).sqrt();
            wood.cluster(c, [x, cy.min(top), z], (rh, 1.9), 0.3, rng.next());
            cy += 2;
        }
        wood.leaf(c, [x, top + 1, z], 1);
        wood.leaf(c, [x, top + 2, z], 2);
        if rng.chance(0.35) {
            for _ in 0..rng.int(1, 3) {
                let side = rng.below(4);
                let [dx, dz] = DIRS[side];
                let block = self.decor.shelf_mushroom[side];
                c.place(x + dx, y + rng.int(0, 3), z + dz, block, Layer::Decor);
            }
        }
        litter(c, &self.decor, [x, y, z], 4.0, 14, &mut rng);
    }
}
