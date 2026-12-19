//! Birches: slender white trunks with a narrow, airy crown in their upper half, short twigs
//! with small clusters below it; old-growth birches and giants rise far taller. Some carry a
//! bee nest, forest birches drop leaf litter, a few lie fallen with mushrooms.

use soulgen_core::block::{BiomeId, BlockId};
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{Moulder, Rng, bee_nest, f, fallen, height, litter, round};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{among, biome, centre, reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[
            ("forest", 2.5),
            ("flower_forest", 2.0),
            ("birch_forest", 7.0),
            ("old_growth_birch_forest", 7.0),
            ("meadow", 0.12),
            ("dark_forest", 1.0),
        ]),
        min_height: 7,
        max_height: 15,
        giant: 0.5,
        fallen: 0.03,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let birch = Birch {
        wood: Wood::new(r, "birch", "birch")?,
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
        old_growth: [biome(r, "old_growth_birch_forest")],
        litter: [biome(r, "forest"), biome(r, "dark_forest")],
    };
    Ok((Box::new(birch), Needs::SOIL))
}

#[derive(Debug)]
struct Birch {
    wood: Wood,
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
    /// Biomes of tall old birches.
    old_growth: [Option<BiomeId>; 1],
    /// Biomes where birches drop leaf litter.
    litter: [Option<BiomeId>; 2],
}

impl TreeSpecies for Birch {
    fn name(&self) -> &'static str {
        "birch"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        if tree.form == Form::Fallen {
            let moulder = Moulder {
                mushrooms: 0.15,
                ..Moulder::default()
            };
            let length = height(tree, 5, 10);
            fallen(
                c,
                (&self.wood, &self.decor),
                tree,
                length,
                moulder,
                &mut rng,
            );
            return;
        }
        let tall = among(&self.old_growth, tree.biome);
        let h = match tree.form {
            Form::Giant => max + rng.int(7, 12),
            _ if tall => round(f(height(tree, min, max)) * 1.4),
            _ => height(tree, min, max),
        }
        .min(34);
        let (x, y, z) = (tree.x, tree.y, tree.z);
        self.wood.trunk(c, [x, y, z], h, 1, self.dirt);
        let top = y + h - 1;
        let crown_base = y + round(f(h) * rng.range(0.45, 0.6));
        // Clusters along the upper trunk, narrowing upwards.
        let mut cy = top;
        let span = f(top - crown_base).max(1.0);
        while cy >= crown_base {
            let t = f(top - cy) / span;
            let r = 1.3 + t * rng.range(0.9, 1.5);
            self.wood.cluster(c, [x, cy, z], (r, 1.7), 0.4, rng.next());
            cy -= 2;
        }
        self.wood.leaf(c, [x, top + 1, z], 1);
        self.wood.leaf(c, [x, top + 2, z], 2);
        // A few short twigs below and in the crown.
        let n = usize::try_from(rng.int(1, 3) + i32::from(h > 16)).unwrap_or(1);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(&mut rng, start, i, n);
            let from = centre(x, rng.int(crown_base - 2, top - 2), z, 1);
            let to = reach(from, dir, rng.range(1.5, 2.6), rng.range(0.5, 1.5));
            let tip = self.wood.branch(c, from, to);
            self.wood.cluster(c, tip, (1.8, 1.4), 0.4, rng.next());
        }
        if among(&self.litter, tree.biome) {
            litter(c, &self.decor, [x, y, z], 4.0, 10, &mut rng);
        }
        if rng.chance(0.03) {
            bee_nest(c, &self.decor, [x, crown_base - 1, z], &mut rng);
        }
    }
}
