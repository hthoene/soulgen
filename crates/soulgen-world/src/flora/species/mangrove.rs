//! Mangroves: a trunk lifted above mud and water on arching prop roots that reach down into
//! the mud (muddy roots there), moss on the roots, an upward-branching crown with hanging
//! propagules and vines, now and then a bee nest. Giants grow tall with wide root fans.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Layer, Spot, Tree, TreeSpecies};

use super::super::blocks::{self, Decor, Wood};
use super::super::shape::{Crown, Rng, Y, bee_nest, f, height, round, vines};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{centre, reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("mangrove_swamp", 9.0)]),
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
    let r = at.resolver;
    let mangrove = Mangrove {
        wood: Wood::new(r, "mangrove", "mangrove")?,
        decor: at.decor.clone(),
        roots: [
            blocks::block(r, "mangrove_roots", "waterlogged=false")?,
            blocks::block(r, "mangrove_roots", "waterlogged=true")?,
        ],
        muddy_roots: blocks::block(r, "muddy_mangrove_roots", "axis=y")?,
        heights: (options.min_height, options.max_height),
    };
    let needs = Needs {
        ground: &[Spot::Soil, Spot::Mud],
        water: 4,
    };
    Ok((Box::new(mangrove), needs))
}

#[derive(Debug)]
struct Mangrove {
    wood: Wood,
    decor: Decor,
    /// Roots in air and in water (waterlogged).
    roots: [BlockId; 2],
    muddy_roots: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Mangrove {
    fn name(&self) -> &'static str {
        "mangrove"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let giant = tree.form == Form::Giant;
        let h = if giant {
            max + rng.int(3, 6)
        } else {
            height(tree, min, max)
        };
        let (x, z) = (tree.x, tree.z);
        let base = tree.y + rng.int(1, 3) + i32::from(giant);
        let roots = if giant { rng.int(7, 10) } else { rng.int(4, 7) };
        let mut crown = Crown::default();
        self.prop_roots(c, tree, (base, roots), &mut rng);
        let top = base + h - 1;
        for ty in base..=top {
            self.wood.log(c, [x, ty, z], Y);
        }
        let n = usize::try_from(rng.int(1, 3) + i32::from(giant)).unwrap_or(1);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(&mut rng, start, i, n);
            let from = centre(x, base + round(f(h) * rng.range(0.45, 0.75)), z, 1);
            let length = rng.range(2.0, 3.5);
            let tip = self
                .wood
                .branch(c, from, reach(from, dir, length, length + 1.0));
            crown.cluster(&self.wood, c, tip, (2.8, 1.9), rng.next());
        }
        crown.cluster(&self.wood, c, [x, top, z], (3.2, 2.1), rng.next());
        for _ in 0..30 {
            let age = rng.below(5);
            if let Some((p, _)) = crown.below(&mut rng) {
                c.place(p[0], p[1], p[2], self.decor.propagule[age], Layer::Decor);
            }
        }
        vines(c, &self.decor, &crown, &mut rng, (10, 4));
        if rng.chance(0.01) {
            bee_nest(c, &self.decor, [x, top - 3, z], &mut rng);
        }
    }
}

impl Mangrove {
    /// `count` roots arching out and down from the trunk's foot at `base` until they reach
    /// the ground, where they turn mud into muddy roots; roots under the water's surface are
    /// waterlogged, moss grows on those above it.
    fn prop_roots(
        &self,
        c: &mut Canvas<'_, '_>,
        tree: &Tree,
        (base, count): (i32, i32),
        rng: &mut Rng,
    ) {
        let n = usize::try_from(count).unwrap_or(4);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let step = rng.range(0.6, 1.0);
            let mut y = base - 1 + rng.int(0, 1);
            for k in 0..10 {
                let moss = rng.chance(0.5);
                let d = f(k) * step + 0.6;
                let px = tree.x + round(dir[0] * d);
                let pz = tree.z + round(dir[1] * d);
                let spot = c.spot(px, y, pz);
                if spot == Spot::Mud {
                    c.place(px, y, pz, self.muddy_roots, Layer::Ground);
                }
                if spot.is_ground() || !(spot.is_open() || spot == Spot::Water) {
                    break;
                }
                let wet = tree.water > 0 && y < tree.y;
                c.place(px, y, pz, self.roots[usize::from(wet)], Layer::Log);
                if moss && !wet && y >= tree.y {
                    c.place(px, y + 1, pz, self.decor.moss_carpet, Layer::Decor);
                }
                if k > 0 {
                    y -= 1;
                }
            }
        }
    }
}
