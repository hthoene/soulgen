//! Jungle trees in three storeys: bushes (a jungle log under oak leaves) in the understory,
//! jungle trees with a few limbs under a broad crown, and emergent giants on 2×2 trunks with
//! buttress roots, limbs at several heights and a wide canopy. Trunks carry cocoa and vines,
//! crowns hang with long vines; every tree brings a few bushes around its foot. A few lie
//! fallen, the stump wrapped in vines.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Layer, Spot, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{
    Crown, DIRS, Moulder, Rng, X, Y, Z, f, fallen, height, opposite, round, surface, trunk_vines,
    vines,
};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{centre, reach, spread};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[
            ("jungle", 12.0),
            ("sparse_jungle", 2.5),
            ("bamboo_jungle", 4.0),
        ]),
        min_height: 8,
        max_height: 16,
        giant: 0.9,
        fallen: 0.02,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let wood = at.wood("jungle", "jungle")?;
    let jungle = Jungle {
        bush: wood.with_leaves(&Wood::new(r, "oak", "oak")?),
        wood,
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(jungle), Needs::SOIL))
}

#[derive(Debug)]
struct Jungle {
    wood: Wood,
    /// Jungle logs with oak leaves: the bushes.
    bush: Wood,
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Jungle {
    fn name(&self) -> &'static str {
        "jungle"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let at = [tree.x, tree.y, tree.z];
        if tree.form == Form::Fallen {
            let moulder = Moulder {
                mushrooms: 0.1,
                shelves: 0.0,
                vines: true,
            };
            let length = height(tree, 5, 11);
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
        if tree.form == Form::Standing && tree.size < 0.3 {
            self.bush(c, at, &mut rng);
            return;
        }
        let mut crown = Crown::new();
        let (width, trunk_top) = if tree.form == Form::Giant || tree.size > 0.78 {
            let extra = if tree.form == Form::Giant {
                rng.int(10, 16)
            } else {
                rng.int(4, 8)
            };
            self.giant(tree, c, (&mut rng, &mut crown), (max + extra).min(40))
        } else {
            self.tree(tree, c, (&mut rng, &mut crown), height(tree, min, max))
        };
        trunk_vines(
            c,
            &self.decor,
            [tree.x, tree.z, width],
            (tree.y, trunk_top),
            &mut rng,
            0.25,
        );
        self.cocoa(
            c,
            [tree.x, tree.z, width],
            (tree.y + 2, trunk_top),
            &mut rng,
        );
        let hanging = if width == 2 { (90, 10) } else { (40, 6) };
        vines(c, &self.decor, &crown, &mut rng, hanging);
        for _ in 0..rng.int(1, 3) {
            let (dx, dz) = (rng.int(-5, 5), rng.int(-5, 5));
            if dx.abs() + dz.abs() < 3 || c.on_lane(tree.x + dx, tree.z + dz, 3.0) {
                continue;
            }
            if let Some((g, Spot::Soil)) = surface(c, tree.x + dx, tree.z + dz, tree.y - 1) {
                self.bush(c, [tree.x + dx, g + 1, tree.z + dz], &mut rng);
            }
        }
    }
}

impl Jungle {
    /// A bush: one log under a low mound of oak leaves.
    fn bush(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], rng: &mut Rng) {
        self.bush.log(c, [x, y, z], Y);
        let r = rng.range(1.8, 2.8);
        self.bush.cluster(c, [x, y, z], (r, 1.6), 0.4, rng.next());
    }

    /// A jungle tree: a straight trunk with two to four limbs near the top under a broad crown.
    fn tree(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        (rng, crown): (&mut Rng, &mut Crown),
        h: i32,
    ) -> (i32, i32) {
        let (x, y, z) = (tree.x, tree.y, tree.z);
        self.wood.trunk(c, [x, y, z], h, 1, self.dirt);
        let top = y + h - 1;
        let n = usize::try_from(rng.int(2, 4)).unwrap_or(2);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let from = centre(x, top - rng.int(1, 4), z, 1);
            let length = rng.range(2.0, 3.5);
            let tip = self
                .wood
                .branch(c, from, reach(from, dir, length, rng.range(1.0, 2.0)));
            crown.cluster(&self.wood, c, tip, (rng.range(2.4, 3.0), 1.6), rng.next());
        }
        crown.cluster(&self.wood, c, [x, top, z], (3.4, 2.0), rng.next());
        crown.cluster(&self.wood, c, [x, top + 1, z], (2.0, 1.5), rng.next());
        (1, top - 1)
    }

    /// An emergent giant: a 2×2 trunk on buttress roots, limbs at several heights and a wide
    /// canopy over the trunk's top.
    fn giant(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        (rng, crown): (&mut Rng, &mut Crown),
        h: i32,
    ) -> (i32, i32) {
        let (x, y, z) = (tree.x, tree.y, tree.z);
        self.wood.trunk(c, [x, y, z], h, 2, self.dirt);
        self.buttresses(c, [x, y, z], rng);
        let top = y + h - 1;
        let n = usize::try_from(rng.int(3, 5)).unwrap_or(3);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let at = top - round(f(h) * rng.range(0.08, 0.4));
            let from = centre(x, at, z, 2);
            let length = rng.range(3.5, 6.5);
            let tip = self
                .wood
                .branch(c, from, reach(from, dir, length, rng.range(1.5, 3.5)));
            crown.cluster(&self.wood, c, tip, (rng.range(2.8, 3.6), 2.0), rng.next());
        }
        for dx in 0..2 {
            for dz in 0..2 {
                let px = x + dx * 3 - 1;
                let pz = z + dz * 3 - 1;
                let from = centre(x + dx, top, z + dz, 1);
                let tip = self.wood.branch(c, from, [f(px), f(top + 1), f(pz)]);
                crown.cluster(&self.wood, c, tip, (3.8, 2.2), rng.next());
            }
        }
        crown.cluster(&self.wood, c, [x, top + 2, z], (3.0, 1.8), rng.next());
        (2, top - 2)
    }

    /// Buttress roots: from each side of a 2×2 trunk a ridge of logs running out and down to
    /// the ground, 2 to 4 blocks long.
    fn buttresses(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], rng: &mut Rng) {
        for (side, [dx, dz]) in DIRS.iter().enumerate() {
            let offset = rng.int(0, 1);
            let (sx, sz) = match side {
                0 => (x + offset, z - 1),
                1 => (x + 2, z + offset),
                2 => (x + offset, z + 2),
                _ => (x - 1, z + offset),
            };
            let length = rng.int(2, 4);
            let axis = if *dx == 0 { Z } else { X };
            for i in 0..length {
                let (px, pz) = (sx + dx * i, sz + dz * i);
                let ridge = (length - i).min(3);
                for ry in 0..ridge {
                    self.wood
                        .log(c, [px, y + ry, pz], if ry == 0 { axis } else { Y });
                }
            }
        }
    }

    /// Cocoa on the trunk sides from `y0` to `y1`: a few pods per tree, of every age.
    fn cocoa(
        &self,
        c: &mut Canvas<'_, '_>,
        [x, z, width]: [i32; 3],
        (y0, y1): (i32, i32),
        rng: &mut Rng,
    ) {
        if !rng.chance(0.4) {
            return;
        }
        for _ in 0..rng.int(1, 4) {
            let side = rng.below(4);
            let along = rng.int(0, width - 1);
            let (px, pz) = match side {
                0 => (x + along, z - 1),
                1 => (x + width, z + along),
                2 => (x + along, z + width),
                _ => (x - 1, z + along),
            };
            let py = rng.int(y0, y1.max(y0));
            let age = rng.below(3);
            // A pod faces the log it hangs on: the side opposite its position.
            let block = self.decor.cocoa[opposite(side)][age];
            c.place(px, py, pz, block, Layer::Decor);
        }
    }
}
