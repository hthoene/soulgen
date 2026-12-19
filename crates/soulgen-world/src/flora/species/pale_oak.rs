//! Pale oaks: the dark oak's thick trunk and dome, grown taller and gnarled, with pale moss
//! hanging from the leaves and carpeting the ground around the foot. One in ten hides a
//! dormant creaking heart in its trunk, as Vanilla's pale gardens do.

use soulgen_core::block::BlockId;
use soulgen_core::tree::{Canvas, Form, Layer, Tree, TreeSpecies};

use super::super::blocks::{Decor, Heart, Wood};
use super::super::shape::{Crown, Rng, hang, height, scatter};
use super::super::{Build, Needs, SpeciesOptions, biomes};
use super::dark_oak::Dome;

pub(crate) fn options() -> SpeciesOptions {
    SpeciesOptions {
        biomes: biomes(&[("pale_garden", 9.0)]),
        min_height: 7,
        max_height: 13,
        giant: 0.6,
        ..SpeciesOptions::default()
    }
}

pub(crate) fn build(
    options: &SpeciesOptions,
    at: &Build<'_>,
) -> soulgen_core::Result<(Box<dyn TreeSpecies>, Needs)> {
    let pale_oak = PaleOak {
        dome: Dome {
            wood: Wood::new(at.resolver, "pale_oak", "pale_oak")?,
            dirt: at.dirt,
        },
        decor: at.decor.clone(),
        heart: at.resolver.block(&Heart::state())?,
        heights: (options.min_height, options.max_height),
    };
    Ok((Box::new(pale_oak), Needs::SOIL))
}

#[derive(Debug)]
struct PaleOak {
    dome: Dome,
    decor: Decor,
    heart: BlockId,
    heights: (i32, i32),
}

impl TreeSpecies for PaleOak {
    fn name(&self) -> &'static str {
        "pale_oak"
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
        let (x, y, z) = (tree.x, tree.y, tree.z);
        let heart = rng.chance(0.1);
        let (hx, hy, hz) = (x + rng.int(0, 1), y + rng.int(1, 3), z + rng.int(0, 1));
        let mut crown = Crown::default();
        self.dome.grow(tree, c, (&mut rng, &mut crown), h, giant);
        if heart {
            c.place(hx, hy, hz, self.heart, Layer::Core);
        }
        let [tip, stem] = self.decor.pale_hanging_moss;
        for _ in 0..40 {
            let len = rng.int(1, 3);
            if let Some((top, _)) = crown.below(&mut rng) {
                hang(c, stem, top, len - 1);
                hang(c, tip, [top[0], top[1] - len + 1, top[2]], 1);
            }
        }
        let carpet = self.decor.pale_moss_carpet;
        scatter(c, [x, y, z], 4.5, 22, &mut rng, &|_| carpet);
    }
}
