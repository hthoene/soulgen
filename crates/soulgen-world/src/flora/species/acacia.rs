//! Acacias: a trunk leaning away from the vertical, forking into two or three limbs that run
//! out diagonally, each carrying a flat umbrella crown; giants spread their umbrellas far wider.
//! Now and then a vine hangs from the crown.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{Crown, Rng, f, height, round, vines};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{COMPASS, reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[
            ("savanna", 1.2),
            ("savanna_plateau", 1.5),
            ("windswept_savanna", 1.5),
        ]),
        min_height: 6,
        max_height: 10,
        giant: 0.6,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let acacia = Acacia {
        wood: Wood::new(at.resolver, "acacia", "acacia")?,
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(acacia), Needs::SOIL))
}

#[derive(Debug)]
struct Acacia {
    wood: Wood,
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Acacia {
    fn name(&self) -> &'static str {
        "acacia"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let giant = tree.form == Form::Giant;
        let (min, max) = self.heights;
        let h = if giant {
            max + rng.int(2, 4)
        } else {
            height(tree, min, max)
        };
        let (x, y, z) = (tree.x, tree.y, tree.z);
        // A straight foot, then the lean.
        let foot = round(f(h) * rng.range(0.3, 0.5)).max(2);
        self.wood.trunk(c, [x, y, z], foot, 1, self.dirt);
        let lean = COMPASS[rng.below(16)];
        let base = [f(x), f(y + foot - 1), f(z)];
        let fork_height = f(h - foot) * rng.range(0.5, 0.7);
        let fork = self
            .wood
            .branch(c, base, reach(base, lean, fork_height * 0.7, fork_height));
        let fork = [f(fork[0]), f(fork[1]), f(fork[2])];
        let n = if giant { rng.int(3, 4) } else { rng.int(2, 3) };
        let n = usize::try_from(n).unwrap_or(2);
        let start = rng.below(16);
        let mut crown = Crown::default();
        for i in 0..n {
            let dir = spread(&mut rng, start, i, n);
            let length = if giant {
                rng.range(3.5, 6.0)
            } else {
                rng.range(2.0, 3.6)
            };
            let tip = self.wood.branch(
                c,
                fork,
                reach(fork, dir, length, length * rng.range(0.6, 0.9)),
            );
            let wide = if giant {
                rng.range(3.6, 4.0)
            } else {
                rng.range(2.8, 3.8)
            };
            crown.cluster(&self.wood, c, tip, (wide, 0.8), rng.next());
            let cap = [tip[0], tip[1] + 1, tip[2]];
            crown.cluster(&self.wood, c, cap, (wide * 0.6, 0.6), rng.next());
        }
        if rng.chance(0.15) {
            vines(c, &self.decor, &crown, &mut rng, (12, 3));
        }
    }
}
