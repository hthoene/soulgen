//! Huge mushrooms of dark forests: red ones with a dome whose sides hang down, brown ones with
//! a wide flat cap; giants on taller stems with broader caps.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Layer, Tree, TreeSpecies};

use super::super::blocks;
use super::super::shape::{Rng, height};
use super::super::{Build, Needs, SpeciesOptions, biomes};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("dark_forest", 0.6)]),
        min_height: 5,
        max_height: 8,
        giant: 0.4,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let mushroom = HugeMushroom {
        stem: blocks::block(r, "mushroom_stem", "")?,
        red: blocks::block(r, "red_mushroom_block", "")?,
        brown: blocks::block(r, "brown_mushroom_block", "")?,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(mushroom), Needs::SOIL))
}

#[derive(Debug)]
struct HugeMushroom {
    stem: BlockId,
    red: BlockId,
    brown: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for HugeMushroom {
    fn name(&self) -> &'static str {
        "huge_mushroom"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let giant = tree.form == Form::Giant;
        let h = if giant {
            max + rng.int(3, 5)
        } else {
            height(tree, min, max)
        };
        let (x, y, z) = (tree.x, tree.y, tree.z);
        for ty in y..y + h {
            c.place(x, ty, z, self.stem, Layer::Log);
        }
        let top = y + h;
        let r = if giant { 3 } else { 2 };
        if rng.chance(0.65) {
            // Red: a dome, its sides hanging three blocks down.
            for dy in -3..=0 {
                let ring = if dy == 0 { r - 1 } else { r };
                square(c, [x, top + dy, z], ring, dy != 0, self.red);
            }
        } else {
            square(c, [x, top, z], r + 1, false, self.brown);
        }
    }
}

/// A square cap layer of radius `r` around `(x, y, z)` without its corners; `rim` leaves the
/// inside open (the hanging sides of a dome).
fn square(c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], r: i32, rim: bool, block: BlockId) {
    for dz in -r..=r {
        for dx in -r..=r {
            let edge = dx.abs() == r || dz.abs() == r;
            if (dx.abs() == r && dz.abs() == r) || (rim && !edge) {
                continue;
            }
            c.place(x + dx, y, z + dz, block, Layer::Log);
        }
    }
}
