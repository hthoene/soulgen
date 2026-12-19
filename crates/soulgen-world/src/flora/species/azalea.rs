//! Azaleas: small trees on a bending oak trunk with a wide, flat crown of azalea leaves
//! flecked with flowering ones, growing where a lush cave lies below. Like Vanilla's, they turn
//! the ground under them into rooted dirt and send a root down into the cave, from whose
//! ceiling hanging roots dangle.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Layer, Spot, Tree, TreeSpecies};

use super::super::blocks::{self, Decor, Wood};
use super::super::shape::{DIRS, Rng, f, height};
use super::super::{Build, Needs, SpeciesOptions, biomes};

/// Deepest a root reaches looking for the cave, in blocks below the ground.
const ROOT_DEPTH: i32 = 40;

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("lush_caves", 1.2)]),
        min_height: 4,
        max_height: 7,
        giant: 0.0,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let r = at.resolver;
    let azalea = Azalea {
        wood: Wood::new(r, "oak", "azalea")?,
        flowering: Wood::new(r, "oak", "flowering_azalea")?,
        decor: at.decor.clone(),
        rooted_dirt: blocks::block(r, "rooted_dirt", "")?,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(azalea), Needs::SOIL))
}

#[derive(Debug)]
struct Azalea {
    /// Oak logs with azalea leaves.
    wood: Wood,
    /// Oak logs with flowering azalea leaves.
    flowering: Wood,
    decor: Decor,
    rooted_dirt: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for Azalea {
    fn name(&self) -> &'static str {
        "azalea"
    }

    fn grow(&self, tree: &Tree, c: &mut Canvas<'_, '_>) {
        let mut rng = Rng::new(tree.seed);
        let (min, max) = self.heights;
        let h = height(tree, min, max);
        let (x, y, z) = (tree.x, tree.y, tree.z);
        let straight = rng.int(1, 2);
        self.wood.trunk(c, [x, y, z], straight, 1, self.rooted_dirt);
        let [dx, dz] = DIRS[rng.below(4)];
        let bend = rng.int(1, 2);
        let from = [f(x), f(y + straight - 1), f(z)];
        let to = [f(x + dx * bend), f(y + h - 1), f(z + dz * bend)];
        let top = self.wood.branch(c, from, to);
        let flowering = (rng.next(), &self.flowering, 0.25);
        self.wood
            .mixed_cluster(c, top, (rng.range(2.8, 3.4), 1.6), 0.35, flowering);
        let cap = [top[0], top[1] + 1, top[2]];
        self.wood.mixed_cluster(c, cap, (2.0, 1.0), 0.3, flowering);
        self.roots(c, [x, y - 1, z], &mut rng);
    }
}

impl Azalea {
    /// Rooted dirt from the ground at `top` down to the cave below (through soil and rock),
    /// with rooted dirt beside it and hanging roots under the cave's ceiling.
    fn roots(&self, c: &mut Canvas<'_, '_>, [x, top, z]: [i32; 3], rng: &mut Rng) {
        for depth in 0..ROOT_DEPTH {
            let y = top - depth;
            match c.spot(x, y, z) {
                // Air, or another azalea's hanging roots: the cave.
                Spot::Air | Spot::Decor => {
                    self.ceiling(c, [x, y, z], rng);
                    return;
                }
                s if s.is_ground() || s == Spot::Rock => {
                    c.place(x, y, z, self.rooted_dirt, Layer::Root);
                    if depth > 2 && rng.chance(0.25) {
                        let [dx, dz] = DIRS[rng.below(4)];
                        c.place(x + dx, y, z + dz, self.rooted_dirt, Layer::Root);
                    }
                }
                _ => return,
            }
        }
    }

    /// Hanging roots under the cave ceiling around `(x, z)`, where the root broke through at
    /// `y` (the first air).
    fn ceiling(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], rng: &mut Rng) {
        c.place(x, y, z, self.decor.hanging_roots, Layer::Decor);
        for _ in 0..12 {
            let (px, pz) = (x + rng.int(-3, 3), z + rng.int(-3, 3));
            for py in y - 2..=y + 3 {
                let above = c.spot(px, py + 1, pz);
                let open = matches!(c.spot(px, py, pz), Spot::Air | Spot::Decor);
                if open && (above.is_ground() || above == Spot::Rock) {
                    c.place(px, py + 1, pz, self.rooted_dirt, Layer::Root);
                    c.place(px, py, pz, self.decor.hanging_roots, Layer::Decor);
                    break;
                }
            }
        }
    }
}
