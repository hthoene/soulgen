//! Spruces and pines: spruces with conical crowns in alternating tiers from low on the trunk,
//! pines (old growth pine taigas, windswept hills) with tall bare trunks under a small crown,
//! and in old growth taigas and as giants trees on 2×2 trunks with podzol around their foot.
//! A few lie fallen, with mushrooms.

use soulgen_core::block::{BiomeId, BlockId};
use soulgen_core::tree::{Canvas, Form, Tree, TreeSpecies};

use super::super::blocks::{self, Decor, Wood};
use super::super::shape::{Moulder, Rng, f, fallen, ground_cover, height, round};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::{COMPASS, among, biome, centre, reach};

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[
            ("taiga", 7.0),
            ("snowy_taiga", 6.0),
            ("old_growth_pine_taiga", 7.0),
            ("old_growth_spruce_taiga", 7.0),
            ("grove", 5.0),
            ("snowy_plains", 0.12),
            ("ice_spikes", 0.08),
            ("windswept_hills", 0.5),
            ("windswept_gravelly_hills", 0.5),
            ("windswept_forest", 4.0),
            ("dappled_forest", 0.8),
        ]),
        min_height: 7,
        max_height: 18,
        giant: 0.7,
        fallen: 0.03,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let spruce = Spruce {
        wood: Wood::new(r, "spruce", "spruce")?,
        decor: at.decor.clone(),
        dirt: at.dirt,
        podzol: blocks::block(r, "podzol", "snowy=false")?,
        heights: (options.min_height, options.max_height),
        pines: [
            biome(r, "old_growth_pine_taiga"),
            biome(r, "windswept_hills"),
            biome(r, "windswept_gravelly_hills"),
        ],
        old_growth: [
            biome(r, "old_growth_pine_taiga"),
            biome(r, "old_growth_spruce_taiga"),
        ],
    };
    Ok((Box::new(spruce), Needs::SOIL))
}

#[derive(Debug)]
struct Spruce {
    wood: Wood,
    decor: Decor,
    dirt: BlockId,
    podzol: BlockId,
    heights: (i32, i32),
    /// Biomes where some spruces grow as pines.
    pines: [Option<BiomeId>; 3],
    /// Biomes of 2×2 old trees.
    old_growth: [Option<BiomeId>; 2],
}

/// The crown of a spruce or pine: from `base` up to `top` (the trunk's last log), widest
/// `radius` at the bottom.
#[derive(Debug, Clone, Copy)]
struct Crown {
    /// The trunk's (north-west) column.
    x: i32,
    z: i32,
    base: i32,
    top: i32,
    radius: f64,
    /// Trunk columns (1 or 2).
    width: i32,
}

impl TreeSpecies for Spruce {
    fn name(&self) -> &'static str {
        "spruce"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        if tree.form == Form::Fallen {
            let moulder = Moulder {
                mushrooms: 0.12,
                ..Moulder::default()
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
        let pine = among(&self.pines, tree.biome) && rng.chance(0.45);
        let old = among(&self.old_growth, tree.biome);
        let mega = tree.form == Form::Giant || (old && tree.size > 0.55);
        let (x, y, z) = (tree.x, tree.y, tree.z);
        let width = if mega { 2 } else { 1 };
        let h = if tree.form == Form::Giant {
            max + rng.int(12, 20)
        } else if mega {
            round(f(height(tree, min, max)) * 1.5) + 4
        } else {
            height(tree, min, max)
        }
        .min(44);
        self.wood.trunk(c, [x, y, z], h, width, self.dirt);
        let top = y + h - 1;
        let crown = if pine {
            Crown {
                x,
                z,
                base: top - round(f(h) * rng.range(0.25, 0.4)),
                top,
                radius: 1.8 + f(width) * 0.8,
                width,
            }
        } else {
            Crown {
                x,
                z,
                base: y + rng.int(1, 3) + round(f(h) * if mega { 0.3 } else { 0.08 }),
                top,
                radius: (1.6 + f(h) * 0.14).min(if mega { 5.5 } else { 3.8 }),
                width,
            }
        };
        self.tiers(c, crown, &mut rng);
        if mega {
            ground_cover(
                c,
                self.podzol,
                [x, y - 1, z],
                rng.range(3.0, 5.5),
                0.75,
                &mut rng,
            );
        }
    }
}

impl Spruce {
    /// Tiers of leaves around the trunk every block, alternately wide and narrow, shrinking to
    /// a point at the top; wide tiers of big crowns rest on short branches.
    fn tiers(&self, c: &mut Canvas<'_, '_>, crown: Crown, rng: &mut Rng) {
        let Crown {
            x,
            z,
            base,
            top,
            radius,
            width,
        } = crown;
        let span = f(top + 1 - base).max(1.0);
        let mut wide = true;
        for ty in base..=top {
            let t = f(ty - base) / span;
            let full = radius * (1.0 - t) + 0.6;
            let r = if wide { full } else { full * 0.6 };
            wide = !wide;
            if r < 0.9 {
                continue;
            }
            self.tier(c, crown, ty, r, rng);
        }
        // The leader: leaves on top of the trunk.
        for dx in 0..width {
            for dz in 0..width {
                self.wood.leaf(c, [x + dx, top + 1, z + dz], 1);
                self.wood.leaf(c, [x + dx, top + 2, z + dz], 2);
            }
        }
    }

    /// One tier of radius `r` at `y`: a flat disc around every trunk column, with branches
    /// under the widest tiers so their outer leaves stay near a log.
    fn tier(&self, c: &mut Canvas<'_, '_>, crown: Crown, y: i32, r: f64, rng: &mut Rng) {
        let (x0, z0) = (crown.x, crown.z);
        if r > 3.2 {
            let from = centre(x0, y, z0, crown.width);
            let start = rng.below(16);
            for i in 0..4 {
                let dir = COMPASS[(start + i * 4) % 16];
                let tip = self.wood.branch(c, from, reach(from, dir, r - 2.2, -0.4));
                self.wood.cluster(c, tip, (2.4, 0.7), 0.3, rng.next());
            }
        }
        for dx in 0..crown.width {
            for dz in 0..crown.width {
                let r = r.min(4.0);
                self.wood
                    .cluster(c, [x0 + dx, y, z0 + dz], (r, 0.7), 0.25, rng.next());
            }
        }
    }
}
