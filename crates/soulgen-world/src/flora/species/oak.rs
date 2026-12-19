//! Oaks: young trees with a round crown, mature ones with a broad crown on three to five
//! spreading limbs, and old giants on a 2×2 trunk with root flares and heavy, forking limbs.
//! Swamp and jungle oaks hang with vines, a few wooded badlands oaks carry some too; forest oaks drop leaf litter; some carry a bee nest;
//! a few lie fallen, with mushrooms on the trunk.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{Decor, Wood};
use super::super::shape::{
    Crown, Moulder, Rng, Y, bee_nest, f, fallen, height, litter, round, trunk_vines,
    vines as vines_from,
};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{among, biome, centre, reach, spread};

/// The share of oaks in [`Oak::sparse_vines`] biomes that carry a few vines.
const SPARSE_VINES: f64 = 0.2;

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[
            ("plains", 0.15),
            ("sunflower_plains", 0.15),
            ("meadow", 0.12),
            ("forest", 5.0),
            ("flower_forest", 3.0),
            ("dark_forest", 1.5),
            ("windswept_hills", 0.4),
            ("windswept_forest", 2.5),
            ("savanna", 0.25),
            ("wooded_badlands", 4.0),
            ("swamp", 2.5),
            ("jungle", 1.0),
            ("sparse_jungle", 0.5),
            ("bamboo_jungle", 0.4),
            ("river", 0.06),
            ("frozen_river", 0.04),
            ("ocean", 0.08),
            ("deep_ocean", 0.08),
            ("warm_ocean", 0.08),
            ("lukewarm_ocean", 0.08),
            ("deep_lukewarm_ocean", 0.08),
            ("cold_ocean", 0.08),
            ("deep_cold_ocean", 0.08),
            ("frozen_ocean", 0.08),
            ("deep_frozen_ocean", 0.08),
            ("dripstone_caves", 0.15),
            ("deep_dark", 0.15),
        ]),
        min_height: 5,
        max_height: 14,
        giant: 0.6,
        fallen: 0.03,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let oak = Oak {
        wood: Wood::new(r, "oak", "oak")?,
        decor: at.decor.clone(),
        dirt: at.dirt,
        heights: (options.min_height, options.max_height),
        vines: [
            biome(r, "swamp"),
            biome(r, "jungle"),
            biome(r, "sparse_jungle"),
            biome(r, "bamboo_jungle"),
        ],
        sparse_vines: [biome(r, "wooded_badlands")],
        litter: [
            biome(r, "forest"),
            biome(r, "dark_forest"),
            biome(r, "wooded_badlands"),
        ],
    };
    Ok((Box::new(oak), Needs::SOIL))
}

#[derive(Debug)]
struct Oak {
    wood: Wood,
    decor: Decor,
    dirt: BlockId,
    heights: (i32, i32),
    /// Biomes where oaks hang with vines.
    vines: [Option<soulgen_core::block::BiomeId>; 4],
    /// Biomes where a few oaks carry a few vines ([`SPARSE_VINES`]), as Vanilla's there do.
    sparse_vines: [Option<soulgen_core::block::BiomeId>; 1],
    /// Biomes where oaks drop leaf litter.
    litter: [Option<soulgen_core::block::BiomeId>; 3],
}

impl TreeSpecies for Oak {
    fn name(&self) -> &'static str {
        "oak"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let vines = among(&self.vines, tree.biome);
        if tree.form == Form::Fallen {
            let moulder = Moulder {
                mushrooms: 0.12,
                shelves: 0.0,
                vines,
            };
            let length = height(tree, 4, 9);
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
        let mut crown = Crown::default();
        let (low, radius) = match tree.form {
            Form::Giant => self.giant(tree, c, &mut rng, &mut crown),
            _ if tree.size < 0.3 => {
                self.young(tree, c, &mut rng, &mut crown, height(tree, min, max))
            }
            _ => self.spreading(tree, c, &mut rng, &mut crown, height(tree, min, max)),
        };
        let at = [tree.x, tree.y, tree.z];
        if vines {
            vines_from(c, &self.decor, &crown, &mut rng, (50, 5));
            let top = low;
            trunk_vines(
                c,
                &self.decor,
                [tree.x, tree.z, 1],
                (tree.y, top),
                &mut rng,
                0.2,
            );
        } else if among(&self.sparse_vines, tree.biome) && rng.chance(SPARSE_VINES) {
            vines_from(c, &self.decor, &crown, &mut rng, (8, 3));
        }
        if among(&self.litter, tree.biome) {
            litter(c, &self.decor, at, radius + 1.0, 18, &mut rng);
        }
        if rng.chance(0.03) {
            bee_nest(c, &self.decor, [tree.x, low - 1, tree.z], &mut rng);
        }
    }
}

impl Oak {
    /// A young oak: a short trunk under one round crown.
    fn young(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        rng: &mut Rng,
        crown: &mut Crown,
        h: i32,
    ) -> (i32, f64) {
        let h = h.clamp(4, 7);
        self.wood
            .trunk(c, [tree.x, tree.y, tree.z], h - 1, 1, self.dirt);
        let top = tree.y + h - 2;
        let r = rng.range(2.0, 2.8);
        crown.cluster(&self.wood, c, [tree.x, top, tree.z], (r, 2.0), tree.seed);
        (top - 2, r)
    }

    /// A mature oak: limbs spreading from the upper trunk, each ending in a cluster.
    fn spreading(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        rng: &mut Rng,
        crown: &mut Crown,
        h: i32,
    ) -> (i32, f64) {
        let trunk = round(f(h) * rng.range(0.55, 0.7)).max(3);
        self.wood
            .trunk(c, [tree.x, tree.y, tree.z], trunk, 1, self.dirt);
        let top = tree.y + trunk - 1;
        let limbs = rng.int(3, 5);
        let start = rng.below(16);
        let n = usize::try_from(limbs).unwrap_or(3);
        let mut reach_max: f64 = 3.0;
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let from = centre(tree.x, top - rng.int(0, 2), tree.z, 1);
            let length = rng.range(2.0, (f(h) * 0.42).clamp(2.5, 6.5));
            let to = reach(
                from,
                dir,
                length,
                rng.range(length * 0.5, length * 1.0) + 1.0,
            );
            let tip = self.wood.branch(c, from, to);
            let r = rng.range(2.4, 3.3);
            let rv = rng.range(1.8, 2.4);
            crown.cluster(&self.wood, c, tip, (r, rv), rng.next());
            reach_max = reach_max.max(length + r);
        }
        let head = top + 2;
        self.wood.branch(
            c,
            centre(tree.x, top, tree.z, 1),
            centre(tree.x, head, tree.z, 1),
        );
        crown.cluster(
            &self.wood,
            c,
            [tree.x, head, tree.z],
            (3.0, 2.3),
            rng.next(),
        );
        (top - 1, reach_max)
    }

    /// An old giant: a 2×2 trunk with root flares and six to eight heavy limbs that fork into
    /// twigs, each twig ending in a cluster.
    fn giant(
        &self,
        tree: &Tree,
        c: &mut Canvas<'_, '_>,
        rng: &mut Rng,
        crown: &mut Crown,
    ) -> (i32, f64) {
        let (x, y, z) = (tree.x, tree.y, tree.z);
        let h = (self.heights.1 + rng.int(4, 9)).min(30);
        let trunk = round(f(h) * rng.range(0.45, 0.55));
        self.wood.trunk(c, [x, y, z], trunk, 2, self.dirt);
        flares(&self.wood, c, [x, y, z], rng);
        let top = y + trunk - 1;
        let n = usize::try_from(rng.int(6, 8)).unwrap_or(6);
        let start = rng.below(16);
        for i in 0..n {
            let dir = spread(rng, start, i, n);
            let from = centre(x, top - rng.int(0, 3), z, 2);
            let length = rng.range(5.0, 9.0);
            let to = reach(from, dir, length, rng.range(2.5, 5.5));
            let elbow = self.wood.branch(c, from, to);
            for _ in 0..rng.int(1, 2) {
                let start = rng.below(16);
                let twig = spread(rng, start, 0, 1);
                let ef = [f(elbow[0]), f(elbow[1]), f(elbow[2])];
                let to = reach(ef, twig, rng.range(1.5, 3.0), rng.range(1.0, 2.5));
                let tip = self.wood.branch(c, ef, to);
                crown.cluster(&self.wood, c, tip, (3.2, 2.3), rng.next());
            }
            crown.cluster(&self.wood, c, elbow, (3.4, 2.4), rng.next());
        }
        let head = top + 3;
        for dx in 0..2 {
            for dz in 0..2 {
                self.wood.branch(
                    c,
                    centre(x + dx, top, z + dz, 1),
                    centre(x + dx, head, z + dz, 1),
                );
            }
        }
        crown.cluster(&self.wood, c, [x, head + 1, z], (3.8, 2.6), rng.next());
        (top - 2, 12.0)
    }
}

/// Root flares around a 2×2 trunk: logs running out 1–2 blocks at the foot of each side.
pub(super) fn flares(wood: &Wood, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], rng: &mut Rng) {
    use super::super::shape::{DIRS, X, Z};
    for (side, [dx, dz]) in DIRS.iter().enumerate() {
        let axis = if *dx == 0 { Z } else { X };
        for k in 0..2 {
            if !rng.chance(0.6) {
                continue;
            }
            // The side's two columns: offsets along the side, out from the trunk.
            let along = if *dx == 0 { [k, 0] } else { [0, k] };
            let base = match side {
                0 => [x + along[0], z - 1],
                1 => [x + 2, z + along[1]],
                2 => [x + along[0], z + 2],
                _ => [x - 1, z + along[1]],
            };
            wood.log(c, [base[0], y, base[1]], Y);
            let (px, pz) = (base[0] + dx, base[1] + dz);
            if rng.chance(0.5) && c.spot(px, y - 1, pz).is_ground() {
                wood.log(c, [px, y, pz], axis);
            }
        }
    }
}
