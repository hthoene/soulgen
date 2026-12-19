//! Dark oaks: thick 2×2 trunks on root flares, short and broad, under a dense, domed crown
//! that meets its neighbours' into the dark forest's roof; giants rise higher on longer limbs.
//! They drop leaf litter.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{Crown, Rng, f, height, litter};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::oak::flares;
use super::{centre, reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("dark_forest", 8.0)]),
        min_height: 6,
        max_height: 11,
        giant: 0.6,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let dark_oak = DarkOak {
        dome: Dome {
            wood: Wood::new(at.resolver, "dark_oak", "dark_oak")?,
            dirt: at.dirt,
        },
        decor: at.decor.clone(),
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(dark_oak), Needs::SOIL))
}

#[derive(Debug)]
struct DarkOak {
    dome: Dome,
    decor: Decor,
    heights: (i32, i32),
}

impl TreeSpecies for DarkOak {
    fn name(&self) -> &'static str {
        "dark_oak"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let giant = tree.form == Form::Giant;
        let h = if giant {
            max + rng.int(4, 8)
        } else {
            height(tree, min, max)
        };
        self.dome
            .grow(tree, c, (&mut rng, &mut Crown::default()), h, giant);
        litter(c, &self.decor, [tree.x, tree.y, tree.z], 6.0, 24, &mut rng);
    }
}

/// The trunk and domed crown dark and pale oaks share.
#[derive(Debug)]
pub(super) struct Dome {
    pub(super) wood: Wood,
    pub(super) dirt: BlockId,
}

impl Dome {
    /// A 2×2 trunk `h` high with flares, limbs from its upper half and a dome over its top;
    /// returns the Y of the trunk's top.
    pub(super) fn grow(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        (rng, crown): (&mut Rng, &mut Crown),
        h: i32,
        giant: bool,
    ) -> i32 {
        let (x, y, z) = (tree.x, tree.y, tree.z);
        let trunk = (h - 2).max(3);
        self.wood.trunk(c, [x, y, z], trunk, 2, self.dirt);
        flares(&self.wood, c, [x, y, z], rng);
        let top = y + trunk - 1;
        let n = usize::try_from(if giant { rng.int(5, 7) } else { rng.int(2, 4) }).unwrap_or(2);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let from = centre(x, top - rng.int(1, (trunk / 2).max(2)), z, 2);
            let length = if giant {
                rng.range(4.0, 7.5)
            } else {
                rng.range(2.0, 3.8)
            };
            let tip = self
                .wood
                .branch(c, from, reach(from, dir, length, rng.range(1.0, 2.5)));
            crown.cluster(&self.wood, c, tip, (rng.range(3.0, 3.6), 2.2), rng.next());
        }
        for dx in 0..2 {
            for dz in 0..2 {
                let corner = [x + dx * 3 - 1, top + 1, z + dz * 3 - 1];
                let from = centre(x + dx, top, z + dz, 1);
                let tip = self
                    .wood
                    .branch(c, from, [f(corner[0]), f(corner[1]), f(corner[2])]);
                crown.cluster(&self.wood, c, tip, (3.6, 2.3), rng.next());
            }
        }
        crown.cluster(&self.wood, c, [x, top + 2, z], (2.6, 1.6), rng.next());
        top
    }
}
