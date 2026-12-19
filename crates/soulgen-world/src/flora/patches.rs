//! The plants of the surface's patches ([`crate::surface::Patches`]): the flowers of meadows
//! and alpine meadows, the shrubs of heath, moss carpets and mossy stones, reeds, lily pads,
//! seagrass and drifts of snow. They grow in the populate step, after the built-in features and the carvers, on
//! the ground the surface hook painted. They take the place of Vanilla's low grass and flowers in
//! their patches; tall plants, trees and everything else stay.

use std::sync::Arc;

use soulgen_core::Result;
use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::chunk::ChunkData;
use soulgen_core::hook::{Hook, Step};
use soulgen_core::seed::WorldSeed;
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::gradient::gradient2;
use soulgen_noise::hash::{self, mix64};

use super::blocks::{self, SIDES, block};
use super::shape::{Rng, f, round};
use crate::surface::{Kind, Patch, Patches};

/// The flowers of meadows: their dominant kind changes from patch to patch.
const MEADOW: [&str; 11] = [
    "dandelion",
    "poppy",
    "azure_bluet",
    "oxeye_daisy",
    "cornflower",
    "red_tulip",
    "orange_tulip",
    "white_tulip",
    "pink_tulip",
    "allium",
    "lily_of_the_valley",
];
/// The flowers of alpine meadows.
const ALPINE: [&str; 6] = [
    "cornflower",
    "azure_bluet",
    "oxeye_daisy",
    "allium",
    "dandelion",
    "poppy",
];
/// Tall flowers, now and then in meadows.
const TALL: [&str; 3] = ["lilac", "rose_bush", "peony"];
/// Blocks of flowers a carpet of petals holds at most.
const PETALS: usize = 4;
/// Size of the areas one kind of flower dominates, blocks.
const HUE_BLOCKS: f64 = 90.0;
/// Size of the drifts of snow, blocks.
const DRIFT_BLOCKS: f64 = 7.0;
/// The most layers of snow a drift has.
const SNOW_LAYERS: i32 = 6;
/// How deep water lily pads float on at most, blocks.
const LILY_DEPTH: i32 = 3;

/// A flower of a meadow.
#[derive(Debug, Clone, Copy)]
enum Flower {
    One(BlockId),
    /// Carpets of petals: by facing, then by amount.
    Carpet([[BlockId; PETALS]; 4]),
}

/// The plants of the patches of a world, as a populate hook.
#[derive(Debug)]
pub(crate) struct PatchPlants {
    patches: Arc<Patches>,
    kinds: Kinds,
    seed: u64,
    hue: u64,
    drift: u64,
    meadow: Vec<Flower>,
    alpine: Vec<BlockId>,
    tall: Vec<[BlockId; 2]>,
    pink_petals: Flower,
    cherry: u32,
    short_grass: BlockId,
    fern: BlockId,
    bush: BlockId,
    sweet_berries: BlockId,
    azalea: [BlockId; 2],
    moss_carpet: [BlockId; 2],
    mossy_cobblestone: BlockId,
    sugar_cane: BlockId,
    firefly_bush: BlockId,
    lily_pad: BlockId,
    seagrass: BlockId,
    water: BlockId,
    /// Snow by layers (1 to [`SNOW_LAYERS`]).
    snow: Vec<BlockId>,
    ice: BlockId,
    /// Ground among sand and mud sugar cane does not grow on: gravel and clay.
    bare: [BlockId; 2],
}

/// The carpet of petals `name` in every facing and amount.
fn carpet(resolver: &dyn Resolver, name: &str) -> Result<Flower> {
    let mut states = [[BlockId(0); PETALS]; 4];
    for (facing, row) in SIDES.iter().zip(&mut states) {
        for (amount, state) in (1..).zip(row.iter_mut()) {
            *state = block(
                resolver,
                name,
                &format!("facing={facing},flower_amount={amount}"),
            )?;
        }
    }
    Ok(Flower::Carpet(states))
}

impl PatchPlants {
    pub(crate) fn new(
        patches: Arc<Patches>,
        seed: WorldSeed,
        resolver: &dyn Resolver,
    ) -> Result<Self> {
        let one = |name: &str| block(resolver, name, "");
        let mut meadow = MEADOW
            .iter()
            .map(|name| one(name).map(Flower::One))
            .collect::<Result<Vec<_>>>()?;
        meadow.push(carpet(resolver, "wildflowers")?);
        Ok(Self {
            patches,
            kinds: blocks::kinds(resolver)?,
            seed: seed.derive("flora.patches"),
            hue: seed.derive("flora.patches.hue"),
            drift: seed.derive("flora.patches.drift"),
            meadow,
            alpine: ALPINE.iter().map(|name| one(name)).collect::<Result<_>>()?,
            tall: TALL
                .iter()
                .map(|name| {
                    Ok([
                        block(resolver, name, "half=lower")?,
                        block(resolver, name, "half=upper")?,
                    ])
                })
                .collect::<Result<_>>()?,
            pink_petals: carpet(resolver, "pink_petals")?,
            cherry: resolver.biome("minecraft:cherry_grove")?.0,
            short_grass: one("short_grass")?,
            fern: one("fern")?,
            bush: one("bush")?,
            sweet_berries: block(resolver, "sweet_berry_bush", "age=3")?,
            azalea: [one("azalea")?, one("flowering_azalea")?],
            moss_carpet: [one("moss_carpet")?, one("pale_moss_carpet")?],
            mossy_cobblestone: one("mossy_cobblestone")?,
            sugar_cane: one("sugar_cane")?,
            firefly_bush: one("firefly_bush")?,
            lily_pad: one("lily_pad")?,
            seagrass: one("seagrass")?,
            water: block(resolver, "water", "level=0")?,
            snow: (1..=SNOW_LAYERS)
                .map(|n| block(resolver, "snow", &format!("layers={n}")))
                .collect::<Result<_>>()?,
            ice: one("ice")?,
            bare: [one("gravel")?, one("clay")?],
        })
    }

    /// The plants of a column whose ground's top is `y`, in a ground patch.
    fn ground(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], patch: Patch, biome: u32) {
        let mut rng = Rng::new(hash::at2(self.seed, x, z));
        let s = patch.strength;
        let plant = match patch.kind {
            Kind::Meadow => {
                if !rng.chance(0.3 + 0.55 * s) {
                    return;
                }
                return self.flower(c, [x, y, z], biome, &mut rng);
            }
            Kind::Alpine => {
                if !rng.chance(0.15 + 0.4 * s) {
                    return;
                }
                if rng.chance(0.35) {
                    self.short_grass
                } else {
                    let pick = self.dominant(x, z, self.alpine.len(), &mut rng);
                    self.alpine.get(pick).copied().unwrap_or(self.short_grass)
                }
            }
            Kind::Heath => {
                if !rng.chance(0.12 + 0.25 * s) {
                    return;
                }
                match rng.unit() {
                    r if r < 0.3 => self.fern,
                    r if r < 0.5 => self.short_grass,
                    r if r < 0.65 => self.bush,
                    r if r < 0.8 => self.sweet_berries,
                    r if r < 0.92 => self.azalea[0],
                    _ => self.azalea[1],
                }
            }
            Kind::Moss => {
                if !rng.chance(0.15 + 0.45 * s) {
                    return;
                }
                match rng.unit() {
                    r if r < 0.8 => self.moss_carpet[usize::from(patch.pale)],
                    r if r < 0.94 => self.fern,
                    _ => {
                        // A mossy stone, half sunk.
                        c.place(x, y, z, self.mossy_cobblestone, Layer::Rock);
                        if rng.chance(0.5) {
                            c.place(x, y + 1, z, self.mossy_cobblestone, Layer::Rock);
                        }
                        return;
                    }
                }
            }
            Kind::Reeds | Kind::Salt | Kind::Snow | Kind::Pool => return,
        };
        c.place(x, y + 1, z, plant, Layer::Decor);
    }

    /// The flower of a meadow at `(x, y + 1, z)`: mostly the patch's dominant kind.
    fn flower(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], biome: u32, rng: &mut Rng) {
        let n = self.meadow.len();
        let dominant = self.dominant(x, z, n, rng);
        let flower = if biome == self.cherry && rng.chance(0.7) {
            self.pink_petals
        } else {
            match rng.unit() {
                r if r < 0.84 => self.meadow.get(dominant).copied(),
                r if r < 0.94 => self.meadow.get(rng.below(n)).copied(),
                r if r < 0.97 => {
                    let Some([lower, upper]) = self.tall.get(rng.below(self.tall.len())).copied()
                    else {
                        return;
                    };
                    if c.spot(x, y + 2, z) == Spot::Air {
                        c.place(x, y + 1, z, lower, Layer::Decor);
                        c.place(x, y + 2, z, upper, Layer::Decor);
                    }
                    return;
                }
                _ => Some(Flower::One(self.short_grass)),
            }
            .unwrap_or(Flower::One(self.short_grass))
        };
        let block = match flower {
            Flower::One(block) => block,
            Flower::Carpet(states) => {
                let (facing, amount) = (rng.below(4), rng.below(PETALS));
                states
                    .get(facing)
                    .and_then(|row| row.get(amount))
                    .copied()
                    .unwrap_or(self.short_grass)
            }
        };
        c.place(x, y + 1, z, block, Layer::Decor);
    }

    /// The kind among `n` that dominates around `(x, z)`, or now and then its neighbour.
    fn dominant(&self, x: i32, z: i32, n: usize, rng: &mut Rng) -> usize {
        let s = 1.0 / HUE_BLOCKS;
        let hue = gradient2(self.hue, f(x) * s, f(z) * s);
        let n = i32::try_from(n).unwrap_or(1).max(1);
        // Wrapped three times over the kinds: each comes about as often.
        let i = round(((hue + 1.0) * 1.5 * f(n)).floor()).rem_euclid(n);
        let i = if rng.chance(0.25) { (i + 1) % n } else { i };
        usize::try_from(i).unwrap_or(0)
    }

    /// A drift of snow layers on ground whose top is `y`, over air or the one layer of snow
    /// Vanilla puts on cold ground; none on ice, where snow does not lie.
    fn drift(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], strength: f64) {
        let s = 1.0 / DRIFT_BLOCKS;
        let n = 0.5 + 0.5 * gradient2(self.drift, f(x) * s, f(z) * s);
        let layers = usize::try_from(round(f(SNOW_LAYERS) * strength * n)).unwrap_or(0);
        let Some(&block) = self.snow.get(layers.saturating_sub(1)) else {
            return;
        };
        let ground = c.get(x, y, z);
        let above = c.get(x, y + 1, z);
        if layers < 2 || ground.is_none_or(|g| g == self.ice) {
            return;
        }
        if above.is_some_and(|a| self.snow.contains(&a)) {
            c.place(x, y + 1, z, block, Layer::Clear);
        } else if c.spot(x, y + 1, z) == Spot::Air {
            c.place(x, y + 1, z, block, Layer::Decor);
        }
    }

    /// Reeds on a shore whose ground's top is `y`, or lily pads and seagrass in water whose
    /// surface is `y`. Like Vanilla's sugar cane, which grows before the water freezes, reeds
    /// also stand beside ice, in place of the snow on the shore.
    fn reeds(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], spot: Spot, strength: f64) {
        let mut rng = Rng::new(mix64(hash::at2(self.seed, x, z) ^ 0x7265));
        if spot == Spot::Water {
            let mut bed = y - 1;
            while bed > y - 8 && c.spot(x, bed, z) == Spot::Water {
                bed -= 1;
            }
            let depth = y - bed;
            if depth <= LILY_DEPTH
                && c.get(x, y, z) == Some(self.water)
                && rng.chance(0.04 + 0.18 * strength)
            {
                c.place(x, y + 1, z, self.lily_pad, Layer::Decor);
            } else if depth >= 2
                && c.spot(x, bed, z) != Spot::Water
                && rng.chance(0.1 + 0.3 * strength)
            {
                place_in_water(c, [x, bed + 1, z], self.seagrass, self.water);
            }
            return;
        }
        let wet = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
            c.spot(x + dx, y, z + dz) == Spot::Water || c.get(x + dx, y, z + dz) == Some(self.ice)
        });
        if !wet || c.get(x, y, z).is_some_and(|b| self.bare.contains(&b)) {
            return;
        }
        // Snow on the shore gives way to the first block.
        let first = if self.snowy(c, x, y + 1, z) {
            Layer::Clear
        } else {
            Layer::Decor
        };
        if rng.chance(0.3 + 0.5 * strength) {
            for dy in 1..=rng.int(1, 3) {
                let layer = if dy == 1 { first } else { Layer::Decor };
                if !c.place(x, y + dy, z, self.sugar_cane, layer) {
                    break;
                }
            }
        } else if rng.chance(0.15) {
            c.place(x, y + 1, z, self.firefly_bush, first);
        }
    }

    /// Whether a layer of snow lies at `(x, y, z)`.
    fn snowy(&self, c: &Canvas<'_, '_>, x: i32, y: i32, z: i32) -> bool {
        c.get(x, y, z).is_some_and(|b| self.snow.contains(&b))
    }
}

/// Puts `block` at `(x, y, z)` if water (a source) is there.
fn place_in_water(c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], block: BlockId, water: BlockId) {
    if c.get(x, y, z) == Some(water) {
        c.place(x, y, z, block, Layer::Log);
    }
}

/// Whether a plant may grow on the ground at `(x, y, z)`: air above it, or a low plant that is
/// not the lower half of a tall one (Vanilla's grass covers most meadows; patches replace it).
fn free(c: &Canvas<'_, '_>, x: i32, y: i32, z: i32) -> bool {
    match c.spot(x, y + 1, z) {
        Spot::Air => true,
        Spot::Plant => c.spot(x, y + 2, z) != Spot::Plant,
        _ => false,
    }
}

/// The top of column `(x, z)`, the highest ground or water below air, plants, trees and
/// decorations, with its spot; searched from `near`, the top of a neighbouring column: up from
/// it through solid blocks, down through open ones.
fn top(c: &Canvas<'_, '_>, x: i32, z: i32, near: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = near.clamp(min_y, max_y);
    while y < max_y && !c.spot(x, y + 1, z).is_open() {
        y += 1;
    }
    while y > min_y {
        let spot = c.spot(x, y, z);
        if !spot.is_open() {
            return Some((y, spot));
        }
        y -= 1;
    }
    None
}

/// The top of column `(x, z)` searched from the sky, skipping air in steps of 4.
fn top_from_sky(c: &Canvas<'_, '_>, x: i32, z: i32) -> Option<(i32, Spot)> {
    let (min_y, max_y) = c.y_range();
    let mut y = max_y;
    while y - 4 > min_y && c.spot(x, y - 4, z) == Spot::Air {
        y -= 4;
    }
    top(c, x, z, y)
}

impl Hook for PatchPlants {
    fn step(&self) -> Step {
        Step::Populate
    }

    fn run(&self, chunk: &mut ChunkData<'_>) {
        let (x0, z0) = (chunk.pos.x * 16, chunk.pos.z * 16);
        let mut c = Canvas::new(chunk, &self.kinds);
        // Each column's search starts at the top of the one before it (or above it).
        let mut row = None;
        for z in z0..z0 + 16 {
            let mut near = row;
            for x in x0..x0 + 16 {
                let found = match near {
                    Some(y) => top(&c, x, z, y),
                    None => top_from_sky(&c, x, z),
                };
                near = found.map(|(y, _)| y);
                if x == x0 {
                    row = near;
                }
                let Some((y, spot)) = found else {
                    continue;
                };
                let above = c.spot(x, y + 1, z);
                let free = free(&c, x, y, z);
                if !free && above != Spot::Decor {
                    continue;
                }
                let Some(biome) = c.biome(x, y, z) else {
                    continue;
                };
                let patch = self.patches.at(x, z, biome, y);
                // Pools grow reeds like reed beds.
                let pool = patch.filter(|p| p.kind == Kind::Pool).map(|p| p.strength);
                if (free || self.snowy(&c, x, y + 1, z))
                    && matches!(spot, Spot::Water | Spot::Sand | Spot::Mud | Spot::Soil)
                    && let Some(strength) = self.patches.reeds(x, z, biome).or(pool)
                {
                    self.reeds(&mut c, [x, y, z], spot, strength);
                }
                match patch {
                    Some(patch) if patch.kind == Kind::Snow => {
                        self.drift(&mut c, [x, y, z], patch.strength);
                    }
                    Some(patch) if spot == Spot::Soil && free => {
                        self.ground(&mut c, [x, y, z], patch, biome);
                    }
                    _ => {}
                }
            }
        }
    }
}
