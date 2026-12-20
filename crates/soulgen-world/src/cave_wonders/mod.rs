//! Cave wonders: what lines and fills the caverns of crystals, glow, lava and steam
//! (`docs/design/caves.md`, C13–C16, section 6), and the guard that keeps the caverns from
//! laying riches bare.
//!
//! - **Crystal caverns**: walls, floors and ceilings in patches of amethyst, calcite and smooth
//!   basalt, buds and clusters on them, giant amethyst spires 5–20 blocks long leaning out of
//!   floors and hanging from ceilings. Never budding amethyst.
//! - **Glow caverns**: a "starry" ceiling of glow lichen speckles in drifting constellations,
//!   curtains of cave vines with glow berries, moss on the floor with a little lichen, sea
//!   pickles in its pools. Their light keeps mobs from spawning there.
//! - **Steam grottos**: a floor of calcite sinter with warm pools one block deep over magma.
//! - **Lava lakes and magma chambers**: lava up to the basin's level, held on every side and
//!   below by rock ([`lava`]); obsidian where water touches it; shores of basalt, blackstone
//!   and a little magma; nothing that burns within [`lava::CLEAR`] blocks; never lava within
//!   that distance of a structure. Magma chambers now and then get a lava fall from the
//!   ceiling into their lake.
//! - **The crystal heart** ([`legends`]): a geode, its rock in shells behind its air
//!   (amethyst, calcite, smooth basalt), buds and clusters on every face of its amethyst, giant
//!   spires. Never budding amethyst.
//! - **The frozen cathedral** ([`legends`]): walls of packed and blue ice with snow, a floor of
//!   blue ice, its columns sheathed in ice, frozen falls down its walls.
//! - **The abyss**: its lava lake as the lava lakes'.
//! - **The underground sea** ([`legends`]): with fantasy on, a ceiling glowing with lichen
//!   and cave vines with glow berries along its cracks.
//! - **Ore guard** ([`guard`]): diamond ore the caverns lay bare turns back into its stone.
//!
//! It runs in the populate step after Vanilla's features and the cave dressing, so what they
//! grew is there to be cleared from the lava's surroundings. It reads the 3 × 3 chunks around a
//! chunk and writes its own chunk only; every decision about a block comes from the seed, the
//! cavern's shape and the blocks read, so chunks agree along their borders. Nothing is placed
//! in or near a structure ([`Canvas::place`]).

mod blocks;
mod dress;
mod guard;
mod lava;
mod legends;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::sync::Arc;

use soulgen_core::block::Resolver;
use soulgen_core::chunk::ChunkData;
use soulgen_core::field::WorldModel;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::object::Extent;
use soulgen_core::tree::{Canvas, Layer};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

use crate::caves::{CavePlan, Sited};
use blocks::Blocks;

/// The kinds a world's caverns are dressed as, by their index in the plan.
#[derive(Debug, Clone, Copy, Default)]
struct Indices {
    crystal: Option<u16>,
    glow: Option<u16>,
    steam: Option<u16>,
    lava: Option<u16>,
    magma: Option<u16>,
    abyss: Option<u16>,
    heart: Option<u16>,
    frozen: Option<u16>,
    /// The underground sea, where its ceiling glows (fantasy on).
    sea: Option<u16>,
}

/// What a cavern is dressed as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dressing {
    Crystal,
    Glow,
    Steam,
    Lava,
    Magma,
    Heart,
    Frozen,
    Sea,
}

impl Indices {
    fn of(&self, kind: u16) -> Option<Dressing> {
        let k = Some(kind);
        [
            (self.crystal, Dressing::Crystal),
            (self.glow, Dressing::Glow),
            (self.steam, Dressing::Steam),
            (self.lava, Dressing::Lava),
            (self.magma, Dressing::Magma),
            (self.abyss, Dressing::Lava),
            (self.heart, Dressing::Heart),
            (self.frozen, Dressing::Frozen),
            (self.sea, Dressing::Sea),
        ]
        .into_iter()
        .find_map(|(i, d)| (i == k).then_some(d))
    }
}

/// The populate hook of the cave wonders.
#[derive(Debug)]
struct CaveWonders {
    plan: Arc<CavePlan>,
    model: Arc<dyn WorldModel>,
    dresser: Dresser,
}

/// What dresses the caverns of a chunk.
#[derive(Debug)]
struct Dresser {
    blocks: Blocks,
    indices: Indices,
    /// Whether exposed diamond ore in caverns is hidden.
    guard: bool,
    seed: u64,
}

thread_local! {
    /// The caverns near the chunk in hand, kept for the life of the thread.
    static NEAR: RefCell<Vec<Sited>> = const { RefCell::new(Vec::new()) };
}

impl Hook for CaveWonders {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let m = lava::CLEAR + 1;
        NEAR.with_borrow_mut(|near| {
            near.clear();
            self.plan.caves_in(
                self.model.as_ref(),
                [x0 - m, z0 - m, x0 + 15 + m, z0 + 15 + m],
                near,
            );
            self.dresser.dress(chunk, near);
        });
    }
}

impl Dresser {
    /// Dresses the chunk's part of the caverns `near` it.
    fn dress(&self, chunk: &mut ChunkData<'_>, near: &[Sited]) {
        if near.is_empty() {
            return;
        }
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let own = [x0, z0, x0 + 15, z0 + 15];
        if self.guard {
            for sited in near.iter().filter(|s| s.reaches(own)) {
                guard::hide_diamonds(&self.blocks, sited, chunk);
            }
        }
        let structures = chunk.structures;
        let mut paint = Paint {
            canvas: Canvas::new(chunk, &self.blocks.kinds),
            blocks: &self.blocks,
            own,
            structures,
            marks: Vec::new(),
        };
        for sited in near {
            let seed = self.seed ^ sited.cavern.seed;
            match self.indices.of(sited.cavern.kind) {
                Some(Dressing::Crystal) if sited.reaches(own) => {
                    dress::crystal(&mut paint, sited, seed);
                }
                Some(Dressing::Glow) if sited.reaches(own) => {
                    dress::glow(&mut paint, sited, seed);
                }
                Some(Dressing::Steam) if sited.reaches(own) => {
                    dress::steam(&mut paint, sited, seed);
                }
                Some(Dressing::Heart) if sited.reaches(own) => {
                    legends::heart(&mut paint, sited, seed);
                }
                Some(Dressing::Frozen) if sited.reaches(own) => {
                    legends::frozen(&mut paint, sited, seed);
                }
                Some(Dressing::Sea) if sited.reaches(own) => {
                    legends::sea(&mut paint, sited, seed);
                }
                Some(Dressing::Lava) => lava::lake(&mut paint, sited, seed, false),
                Some(Dressing::Magma) => lava::lake(&mut paint, sited, seed, true),
                _ => {}
            }
        }
        let marks = std::mem::take(&mut paint.marks);
        drop(paint);
        for [x, y, z] in marks {
            let local = |v: i32, v0: i32| usize::try_from(v - v0 + 16).ok();
            if let (Some(lx), Some(lz)) = (local(x, x0), local(z, z0)) {
                chunk.mark(lx, y, lz);
            }
        }
    }
}

/// The canvas a chunk is painted on: it reads the area around the chunk and writes the chunk
/// only.
struct Paint<'c, 'd> {
    canvas: Canvas<'c, 'd>,
    blocks: &'c Blocks,
    /// The chunk's columns: `x0, z0, x1, z1`.
    own: [i32; 4],
    /// The boxes of the structure pieces reaching the area.
    structures: &'d [Extent],
    /// Blocks to mark for post-processing (lava that must flow): `x, y, z`.
    marks: Vec<[i32; 3]>,
}

impl Paint<'_, '_> {
    /// Whether `(x, z)` is a column of the chunk.
    fn owns(&self, x: i32, z: i32) -> bool {
        let [x0, z0, x1, z1] = self.own;
        (x0..=x1).contains(&x) && (z0..=z1).contains(&z)
    }

    /// Places `block` at `(x, y, z)` in the chunk as `layer` allows ([`Canvas::place`]).
    fn put(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        block: soulgen_core::block::BlockId,
        layer: Layer,
    ) -> bool {
        self.owns(x, z) && self.canvas.place(x, y, z, block, layer)
    }

    /// Whether `(x, y, z)` is air (or a plant or decoration standing in air).
    fn open(&self, x: i32, y: i32, z: i32) -> bool {
        self.canvas
            .get(x, y, z)
            .is_some_and(|b| self.blocks.is_open(b))
    }

    /// Whether `(x, y, z)` is rock a lining may replace.
    fn rock(&self, x: i32, y: i32, z: i32) -> bool {
        self.canvas
            .spot(x, y, z)
            .eq(&soulgen_core::tree::Spot::Rock)
    }

    /// Whether a structure piece lies within `margin` blocks of `(x, y, z)`.
    fn near_structure(&self, x: i32, y: i32, z: i32, margin: i32) -> bool {
        self.structures.iter().any(|b| {
            (b.min[0] - margin..=b.max[0] + margin).contains(&x)
                && (b.min[1] - margin..=b.max[1] + margin).contains(&y)
                && (b.min[2] - margin..=b.max[2] + margin).contains(&z)
        })
    }
}

/// A value in `[0, 1)` for the block position under `seed`.
fn chance(seed: u64, x: i32, y: i32, z: i32) -> f64 {
    hash::unit(mix64(
        seed ^ lattice(x, PRIME_X) ^ lattice(y, PRIME_Y) ^ lattice(z, PRIME_Z),
    ))
}

/// The populate hook of the cave wonders of `plan` on `model`, the underground sea's ceiling
/// glowing where `fantasy` is on; `None` when the world has none of their caverns and no guard.
pub(crate) fn build(
    plan: Arc<CavePlan>,
    guard: bool,
    fantasy: bool,
    seed: u64,
    resolver: &dyn Resolver,
    model: Arc<dyn WorldModel>,
) -> soulgen_core::Result<Option<Box<dyn Hook>>> {
    let sited = |name: &str| CavePlan::kind_index(name).filter(|&k| plan.has_kind(k));
    let indices = Indices {
        crystal: sited("crystal_caverns"),
        glow: sited("glow_caverns"),
        steam: sited("steam_grottos"),
        lava: sited("lava_lakes"),
        magma: sited("magma_chambers"),
        abyss: sited("abyss"),
        heart: sited("crystal_heart"),
        frozen: sited("frozen_cathedral"),
        sea: sited("underground_sea").filter(|_| fantasy),
    };
    let any = [
        indices.crystal,
        indices.glow,
        indices.steam,
        indices.lava,
        indices.magma,
        indices.abyss,
        indices.heart,
        indices.frozen,
        indices.sea,
    ]
    .iter()
    .any(Option::is_some);
    if !plan.any() || !(any || guard) {
        return Ok(None);
    }
    Ok(Some(Box::new(CaveWonders {
        plan,
        model,
        dresser: Dresser {
            blocks: Blocks::new(resolver)?,
            indices,
            guard,
            seed,
        },
    })))
}
