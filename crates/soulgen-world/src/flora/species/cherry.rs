//! Cherries: a short trunk opening into two to four limbs that run out almost level, then
//! turn upwards, each under a wide, fluffy pink crown whose edges hang down; giants spread
//! further. Some carry a bee nest.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{Crown, Rng, bee_nest, f, height, round};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("cherry_grove", 5.0)]),
        min_height: 7,
        max_height: 11,
        giant: 0.6,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let cherry = Cherry {
        wood: Wood::new(at.resolver, "cherry", "cherry")?,
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(cherry), Needs::SOIL))
}

#[derive(Debug)]
struct Cherry {
    wood: Wood,
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Cherry {
    fn name(&self) -> &'static str {
        "cherry"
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
        let foot = round(f(h) * rng.range(0.35, 0.5)).max(2);
        self.wood.trunk(c, [x, y, z], foot, 1, self.dirt);
        let fork = [f(x), f(y + foot - 1), f(z)];
        let n = usize::try_from(if giant { rng.int(3, 4) } else { rng.int(2, 3) }).unwrap_or(2);
        let start = rng.below(16);
        let mut crown = Crown::default();
        for i in 0..n {
            let dir = spread(&mut rng, start, i, n);
            let out = if giant {
                rng.range(3.0, 5.5)
            } else {
                rng.range(1.5, 3.5)
            };
            let elbow = self
                .wood
                .branch(c, fork, reach(fork, dir, out, rng.range(0.5, 1.5)));
            let ef = [f(elbow[0]), f(elbow[1]), f(elbow[2])];
            let up = f(h - foot) - (ef[1] - fork[1]);
            let tip = self.wood.branch(c, ef, reach(ef, dir, 0.8, up.max(1.0)));
            let rh = if giant {
                rng.range(3.8, 4.2)
            } else {
                rng.range(3.3, 4.0)
            };
            crown.cluster(&self.wood, c, tip, (rh, 2.4), rng.next());
        }
        self.hanging_edges(c, &crown, &mut rng);
        if rng.chance(0.05) {
            bee_nest(c, &self.decor, [x, y + foot - 2, z], &mut rng);
        }
    }
}

impl Cherry {
    /// Leaves hanging one or two blocks below the crown's underside.
    fn hanging_edges(&self, c: &mut Canvas<'_, '_>, crown: &Crown, rng: &mut Rng) {
        for _ in 0..40 {
            let len = rng.int(1, 2);
            let Some((p, centre)) = crown.below(rng) else {
                continue;
            };
            let d = (p[0] - centre[0]).abs() + (p[1] - centre[1]).abs() + (p[2] - centre[2]).abs();
            for i in 0..len {
                if d + i <= 6 && c.spot(p[0], p[1] - i, p[2]).is_open() {
                    self.wood.leaf(c, [p[0], p[1] - i, p[2]], d + i);
                }
            }
        }
    }
}
