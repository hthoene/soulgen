//! Lush gardens under light shafts (C18): where a cavern opens to the sky above its floor, a
//! lawn of moss with carpets and dripleaf spreads around the patch of light, azalea trees lean
//! towards it, and cave vines, spore blossoms and hanging roots hang from the ceiling around
//! the shaft. Only the lush caves' own blocks; none under dry or frozen ground.
//!
//! A garden is one object per opening; everything it reads is its own chunk's (the canvas),
//! in the fixed order the objects are drawn.

use soulgen_core::block::{BlockId, Resolver};
use soulgen_core::cave::Opening;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::object::Object;
use soulgen_core::tree::{Canvas, Kinds, Layer, Spot};
use soulgen_noise::hash::{self, PRIME_X, PRIME_Z, lattice, mix64};
use soulgen_noise::{gradient2, gradient3};

use crate::caves::Sited;
use crate::flora::blocks::{Wood, block};
use crate::flora::shape::{Rng, Y, f, round};

/// How far a garden spreads beyond its opening's radius, and its least and largest radius.
const SPREAD: f64 = 9.0;
const RADII: (f64, f64) = (10.0, 24.0);
/// How far a garden's outline swings in, a share of its radius.
const SWING: f64 = 0.3;
/// Least rise from a cavern's floor to the ground at its opening: a light shaft, not a mouth.
const SHAFT_RISE: i32 = 12;
/// Humidity and temperature of the ground above under which no garden grows (deserts,
/// badlands, frozen land).
const DRY: f32 = -0.35;
const FROZEN: f32 = -0.45;
/// The climate fields read above an opening.
const CLIMATE: FieldSet = FieldSet::of(&[Field::Humidity, Field::Temperature]);
/// Blocks between the cells of the grid azaleas stand in, and the share of cells with one.
const TREE_SPACING: i32 = 6;
const TREES: f64 = 0.5;
/// Heights of azalea trees.
const TREE_HEIGHTS: (i32, i32) = (4, 7);
/// The farthest a tree's crown reaches from its trunk.
pub(super) const TREE_REACH: i32 = 6;
/// The longest cave vine.
const VINE: i32 = 10;
/// Shares among moss: carpet, small dripleaf, big dripleaf.
const CARPET: f64 = 0.28;
const SMALL_DRIPLEAF: f64 = 0.03;
const BIG_DRIPLEAF: f64 = 0.015;
/// Shares among a garden's ceiling: vines, spore blossoms, hanging roots.
const VINES: f64 = 0.16;
const SPORE_BLOSSOMS: f64 = 0.012;
const HANGING_ROOTS: f64 = 0.03;
/// Shares among a root cathedral's ceiling: hanging roots (under rooted dirt) and vines; how
/// long its vines grow.
const ROOT_HANGING: f64 = 0.2;
const ROOT_VINES: f64 = 0.12;
const ROOT_VINE: i32 = 16;
/// How far a root of the world tree wanders sideways, and how far its blocks reach on to the
/// rock.
const ROOT_WANDER: f64 = 2.5;
const ROOT_ANCHOR: i32 = 24;
/// Salts.
const LAWN: u64 = 0x1a3;
const ROOF: u64 = 0x200f;
const TREE: u64 = 0x7ee;

/// The blocks of a garden.
#[derive(Debug)]
pub(super) struct Blocks {
    /// Oak logs with azalea and with flowering azalea leaves.
    azalea: [Wood; 2],
    rooted_dirt: BlockId,
    moss: BlockId,
    moss_carpet: BlockId,
    spore_blossom: BlockId,
    hanging_roots: BlockId,
    /// Cave vines: the part above, the tip; without and with glow berries.
    vines: [[BlockId; 2]; 2],
    /// Small dripleaf by facing: lower and upper half.
    small_dripleaf: [[BlockId; 2]; 4],
    /// Big dripleaf by facing: stem and leaf.
    big_dripleaf: [[BlockId; 2]; 4],
}

/// The horizontal facings in the order of [`crate::flora::shape::DIRS`].
const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

impl Blocks {
    pub(super) fn new(r: &dyn Resolver) -> soulgen_core::Result<Self> {
        let b = |name: &str, properties: &str| block(r, name, properties);
        let vines = |berries: &str| -> soulgen_core::Result<[BlockId; 2]> {
            Ok([
                b("cave_vines_plant", &format!("berries={berries}"))?,
                b("cave_vines", &format!("age=25,berries={berries}"))?,
            ])
        };
        let mut small_dripleaf = [[BlockId(0); 2]; 4];
        let mut big_dripleaf = [[BlockId(0); 2]; 4];
        for (i, facing) in FACINGS.iter().enumerate() {
            let half = |half: &str| {
                b(
                    "small_dripleaf",
                    &format!("facing={facing},half={half},waterlogged=false"),
                )
            };
            small_dripleaf[i] = [half("lower")?, half("upper")?];
            big_dripleaf[i] = [
                b(
                    "big_dripleaf_stem",
                    &format!("facing={facing},waterlogged=false"),
                )?,
                b(
                    "big_dripleaf",
                    &format!("facing={facing},tilt=none,waterlogged=false"),
                )?,
            ];
        }
        Ok(Self {
            azalea: [
                Wood::new(r, "oak", "azalea")?,
                Wood::new(r, "oak", "flowering_azalea")?,
            ],
            rooted_dirt: b("rooted_dirt", "")?,
            moss: b("moss_block", "")?,
            moss_carpet: b("moss_carpet", "")?,
            spore_blossom: b("spore_blossom", "")?,
            hanging_roots: b("hanging_roots", "waterlogged=false")?,
            vines: [vines("false")?, vines("true")?],
            small_dripleaf,
            big_dripleaf,
        })
    }

    /// The spots of what it places beyond the trees' own blocks.
    pub(super) fn add_kinds(&self, kinds: &mut Kinds) {
        let decor = self
            .vines
            .iter()
            .flatten()
            .chain(self.small_dripleaf.iter().flatten())
            .chain(self.big_dripleaf.iter().flatten())
            .chain([&self.spore_blossom]);
        for block in decor {
            kinds.add(*block, Spot::Decor, 0);
        }
    }
}

/// What a garden grows towards: a column and how far the garden reaches from it.
#[derive(Debug, Clone, Copy)]
struct Light {
    x: i32,
    z: i32,
    r: f64,
}

/// The radius of the garden under `opening`.
pub(super) fn radius(opening: &Opening) -> f64 {
    (f64::from(opening.radius) * 1.5 + SPREAD).clamp(RADII.0, RADII.1)
}

/// Whether a garden grows under `opening` of cavern `s` with the floor `floor` under it.
pub(super) fn grows(model: &dyn WorldModel, opening: &Opening, floor: i32) -> bool {
    if opening.y - floor < SHAFT_RISE {
        return false;
    }
    let mut out = [ColumnSample::default()];
    model.sample(&[[opening.x, opening.z]], CLIMATE, &mut out);
    let climate = out[0].climate;
    climate.humidity >= DRY && climate.temperature >= FROZEN
}

/// The garden `object` of cavern `s` under `opening`, drawn into `c`.
pub(super) fn draw(
    b: &Blocks,
    s: &Sited,
    opening: &Opening,
    object: &Object,
    c: &mut Canvas<'_, '_>,
) {
    let light = Light {
        x: opening.x,
        z: opening.z,
        r: radius(opening),
    };
    let seed = object.seed;
    let [x0, z0, x1, z1] = c.clip();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let Some(t) = closeness(seed, light, light.r, [x, z]) else {
                continue;
            };
            let Some((floor, ceiling)) = super::caverns::span(s, x, z) else {
                continue;
            };
            lawn(b, seed, [x, z], (floor, ceiling), t, c);
            roof(b, seed, [x, z], (floor, ceiling), t, c);
        }
    }
    trees(b, s, light, object, c);
}

/// The root cathedral `s` in `c`: moss over all its floor, a ceiling of rooted dirt hung with
/// roots, cave vines heavy with glow berries and spore blossoms, azaleas leaning towards its
/// middle.
pub(super) fn cathedral(b: &Blocks, s: &Sited, object: &Object, c: &mut Canvas<'_, '_>) {
    let light = Light {
        x: s.cavern.x,
        z: s.cavern.z,
        r: f(s.cavern.radius) * 1.2,
    };
    let seed = object.seed;
    let [x0, z0, x1, z1] = c.clip();
    for z in z0..=z1 {
        for x in x0..=x1 {
            let Some(span) = super::caverns::span(s, x, z) else {
                continue;
            };
            let t = closeness(seed, light, light.r, [x, z]).unwrap_or(0.0);
            lawn(b, seed, [x, z], span, 0.6 + 0.4 * t, c);
            root_roof(b, seed, [x, z], span, c);
        }
    }
    trees(
        b,
        s,
        Light {
            r: light.r * 0.8,
            ..light
        },
        object,
        c,
    );
}

/// The ceiling of a root cathedral over the column `(x, z)`, where it is rock: rooted dirt in
/// broad patches, hanging roots under it, long cave vines, mostly with glow berries, and now
/// and then a spore blossom.
fn root_roof(
    b: &Blocks,
    seed: u64,
    [x, z]: [i32; 2],
    (floor, ceiling): (i32, i32),
    c: &mut Canvas<'_, '_>,
) {
    let Some(top) = (floor + 1..=ceiling + 6).find(|&y| !c.spot(x, y, z).is_open()) else {
        return;
    };
    if c.spot(x, top, z) != Spot::Rock || c.spot(x, top - 1, z) != Spot::Air {
        return;
    }
    let roll = hash::unit(mix64(
        seed ^ ROOF ^ lattice(x, PRIME_X) ^ lattice(z, PRIME_Z),
    ));
    let dirt = gradient3(seed ^ ROOF, f(x) / 9.0, f(top) / 6.0, f(z) / 9.0) > -0.25;
    let hang = top - 1;
    if dirt {
        c.place(x, top, z, b.rooted_dirt, Layer::Root);
    }
    if dirt && roll < ROOT_HANGING {
        c.place(x, hang, z, b.hanging_roots, Layer::Decor);
    } else if roll < ROOT_HANGING + ROOT_VINES {
        let room = (hang - floor - 3).min(ROOT_VINE);
        let length = round(f64::from(room) * hash::unit(mix64(seed ^ roll.to_bits()))).max(1);
        for k in 0..length {
            if c.spot(x, hang - k, z) != Spot::Air {
                break;
            }
            let berries = usize::from(hash::unit(mix64(seed ^ lattice(hang - k, PRIME_X))) < 0.6);
            let part = usize::from(k == length - 1 || c.spot(x, hang - k - 1, z) != Spot::Air);
            c.place(x, hang - k, z, b.vines[berries][part], Layer::Decor);
            if part == 1 {
                break;
            }
        }
    } else if roll < ROOT_HANGING + ROOT_VINES + SPORE_BLOSSOMS {
        c.place(x, hang, z, b.spore_blossom, Layer::Decor);
    }
}

/// A root of the world tree hanging from the ceiling at `anchor`: oak wood `radius` thick at
/// the ceiling, wandering down `length` blocks; where it reaches the floor it roots there in
/// rooted dirt, else hanging roots hang from its tip. Its blocks reach on to the rock above.
pub(super) fn root(
    b: &Blocks,
    anchor: [i32; 2],
    (floor, ceiling): (i32, i32),
    (length, radius): (i32, f64),
    seed: u64,
    c: &mut Canvas<'_, '_>,
) {
    let wood = &b.azalea[0];
    let end = (ceiling - length).max(floor + 1);
    let grounded = end == floor + 1;
    let axis = |y: i32| {
        let t = f(ceiling - y) / 12.0;
        [
            f(anchor[0]) + ROOT_WANDER * gradient2(seed ^ 0xa1, t, 0.5),
            f(anchor[1]) + ROOT_WANDER * gradient2(seed ^ 0xa2, t, 0.5),
        ]
    };
    let [x0, z0, x1, z1] = c.clip();
    let reach = round((radius + ROOT_WANDER).ceil()) + 1;
    for z in (anchor[1] - reach).max(z0)..=(anchor[1] + reach).min(z1) {
        for x in (anchor[0] - reach).max(x0)..=(anchor[0] + reach).min(x1) {
            let mut drawn: Option<(i32, i32)> = None;
            for y in end..ceiling {
                let t = f(ceiling - y) / f(length.max(1));
                // Thinning towards the tip, flaring again where it roots in the floor.
                let flare = if grounded { 0.6 * (t * t * t) } else { 0.0 };
                let r = radius * ((1.0 - 0.6 * t) + flare) + 0.35;
                let [cx, cz] = axis(y);
                if (f(x) - cx).hypot(f(z) - cz) <= r && wood.log(c, [x, y, z], Y) {
                    drawn = Some(drawn.map_or((y, y), |(lo, _)| (lo, y)));
                }
            }
            let Some((lo, hi)) = drawn else {
                continue;
            };
            // On up to the rock it hangs from.
            for y in hi + 1..=hi + ROOT_ANCHOR {
                if !c.spot(x, y, z).is_open() || !wood.log(c, [x, y, z], Y) {
                    break;
                }
            }
            if grounded {
                let below = (lo - ROOT_ANCHOR..lo)
                    .rev()
                    .find(|&y| !c.spot(x, y, z).is_open());
                if let Some(g) = below {
                    for y in g + 1..lo {
                        wood.log(c, [x, y, z], Y);
                    }
                    c.place(x, g, z, b.rooted_dirt, Layer::Root);
                }
            } else if c.spot(x, lo - 1, z) == Spot::Air {
                c.place(x, lo - 1, z, b.hanging_roots, Layer::Decor);
            }
        }
    }
}

/// How near `(x, z)` lies to the middle of the garden, `0..=1`, if inside its ragged outline.
fn closeness(seed: u64, o: Light, r: f64, [x, z]: [i32; 2]) -> Option<f64> {
    let (dx, dz) = (f(x - o.x), f(z - o.z));
    let edge = r * (1.0 - SWING * (0.5 + 0.5 * gradient2(seed ^ LAWN, f(x) / 11.0, f(z) / 11.0)));
    let d = dx.hypot(dz);
    (d < edge).then(|| 1.0 - d / edge)
}

/// The floor of the column `(x, z)`: moss with carpets and dripleaf, the more the nearer the
/// light (`t`).
fn lawn(
    b: &Blocks,
    seed: u64,
    [x, z]: [i32; 2],
    (floor, ceiling): (i32, i32),
    t: f64,
    c: &mut Canvas<'_, '_>,
) {
    let Some((y, spot)) = c.ground(x, z, ceiling - 1, floor - 6) else {
        return;
    };
    if !matches!(spot, Spot::Rock | Spot::Soil) || c.spot(x, y + 1, z) != Spot::Air {
        return;
    }
    let n = gradient3(seed ^ LAWN, f(x) / 7.0, f(y) / 4.0, f(z) / 7.0);
    if n < 0.3 - 0.9 * t {
        return;
    }
    c.place(x, y, z, b.moss, Layer::Root);
    let roll = hash::unit(mix64(
        seed ^ LAWN ^ lattice(x, PRIME_X) ^ lattice(z, PRIME_Z),
    ));
    let facing =
        usize::try_from(mix64(seed ^ lattice(z, PRIME_X) ^ lattice(x, PRIME_Z)) % 4).unwrap_or(0);
    let free = |c: &Canvas<'_, '_>, h: i32| (1..=h).all(|k| c.spot(x, y + k, z) == Spot::Air);
    if roll < CARPET {
        c.place(x, y + 1, z, b.moss_carpet, Layer::Decor);
    } else if roll < CARPET + SMALL_DRIPLEAF {
        if free(c, 3) {
            let [lower, upper] = b.small_dripleaf[facing];
            c.place(x, y + 1, z, lower, Layer::Decor);
            c.place(x, y + 2, z, upper, Layer::Decor);
        }
    } else if roll < CARPET + SMALL_DRIPLEAF + BIG_DRIPLEAF {
        let stem = 1 + round(((roll - CARPET - SMALL_DRIPLEAF) / BIG_DRIPLEAF) * 3.0).min(3);
        if free(c, stem + 2) {
            let [stalk, leaf] = b.big_dripleaf[facing];
            for k in 1..stem {
                c.place(x, y + k, z, stalk, Layer::Decor);
            }
            c.place(x, y + stem, z, leaf, Layer::Decor);
        }
    }
}

/// The ceiling over the column `(x, z)`, where it is rock: vines, spore blossoms and hanging
/// roots under moss, the more the nearer the light (`t`). Under the open shaft nothing.
fn roof(
    b: &Blocks,
    seed: u64,
    [x, z]: [i32; 2],
    (floor, ceiling): (i32, i32),
    t: f64,
    c: &mut Canvas<'_, '_>,
) {
    let Some(top) = (floor + 1..=ceiling + 6).find(|&y| !c.spot(x, y, z).is_open()) else {
        return;
    };
    if c.spot(x, top, z) != Spot::Rock || c.spot(x, top - 1, z) != Spot::Air {
        return;
    }
    let roll = hash::unit(mix64(
        seed ^ ROOF ^ lattice(x, PRIME_X) ^ lattice(z, PRIME_Z),
    ));
    let share = 0.4 + 0.6 * t;
    let hang = top - 1;
    if roll < VINES * share {
        let n = gradient3(seed ^ ROOF, f(x) / 5.0, f(top) / 5.0, f(z) / 5.0);
        let room = (hang - floor - 3).min(VINE);
        let length = round(f64::from(room) * (0.3 + 0.7 * n.abs()) * t.max(0.4)).max(1);
        c.place(x, top, z, b.moss, Layer::Root);
        let berries = usize::from(roll < VINES * share * 0.25);
        for k in 0..length {
            if c.spot(x, hang - k, z) != Spot::Air {
                break;
            }
            let part = usize::from(k == length - 1 || c.spot(x, hang - k - 1, z) != Spot::Air);
            c.place(x, hang - k, z, b.vines[berries][part], Layer::Decor);
            if part == 1 {
                break;
            }
        }
    } else if roll < (VINES + SPORE_BLOSSOMS) * share {
        c.place(x, hang, z, b.spore_blossom, Layer::Decor);
    } else if roll < (VINES + SPORE_BLOSSOMS + HANGING_ROOTS) * share {
        c.place(x, top, z, b.rooted_dirt, Layer::Root);
        c.place(x, hang, z, b.hanging_roots, Layer::Decor);
    }
}

/// The azalea trees of the garden growing towards `light` reaching into `c`, leaning towards
/// it.
fn trees(b: &Blocks, s: &Sited, light: Light, object: &Object, c: &mut Canvas<'_, '_>) {
    let r = light.r;
    let reach = round(r.ceil()) + TREE_REACH;
    let [x0, z0, x1, z1] = c.clip();
    let cell = |v: i32| v.div_euclid(TREE_SPACING);
    let (ax0, az0) = (
        (light.x - reach).max(x0 - TREE_REACH),
        (light.z - reach).max(z0 - TREE_REACH),
    );
    let (ax1, az1) = (
        (light.x + reach).min(x1 + TREE_REACH),
        (light.z + reach).min(z1 + TREE_REACH),
    );
    for cz in cell(az0)..=cell(az1) {
        for cx in cell(ax0)..=cell(ax1) {
            let h = mix64(object.seed ^ TREE ^ lattice(cx, PRIME_X) ^ lattice(cz, PRIME_Z));
            let mut rng = Rng::new(h);
            let x = cx * TREE_SPACING + rng.int(0, TREE_SPACING - 1);
            let z = cz * TREE_SPACING + rng.int(0, TREE_SPACING - 1);
            let Some(t) = closeness(object.seed, light, r * 0.85, [x, z]) else {
                continue;
            };
            if !rng.chance(TREES * (0.4 + 0.6 * t)) {
                continue;
            }
            let Some((floor, ceiling)) = super::caverns::span(s, x, z) else {
                continue;
            };
            let room = ceiling - floor - 4;
            if room < TREE_HEIGHTS.0 {
                continue;
            }
            let height = rng.int(TREE_HEIGHTS.0, room.min(TREE_HEIGHTS.1));
            tree(b, [x, floor + 1, z], height, light, &mut rng, c);
        }
    }
}

/// An azalea tree standing at `foot`, `height` high, its trunk bending towards `light`.
fn tree(
    b: &Blocks,
    [x, y, z]: [i32; 3],
    height: i32,
    light: Light,
    rng: &mut Rng,
    c: &mut Canvas<'_, '_>,
) {
    let [wood, flowering] = &b.azalea;
    let straight = rng.int(1, 2);
    wood.trunk(c, [x, y, z], straight, 1, b.rooted_dirt);
    let (dx, dz) = (f(light.x - x), f(light.z - z));
    let d = dx.hypot(dz).max(1.0);
    let lean = rng.range(1.0, 3.0).min(d);
    let from = [f(x), f(y + straight - 1), f(z)];
    let to = [
        f(x) + dx / d * lean,
        f(y + height - 1),
        f(z) + dz / d * lean,
    ];
    let top = wood.branch(c, from, to);
    let mixed = (rng.next(), flowering, 0.25);
    wood.mixed_cluster(c, top, (rng.range(2.6, 3.3), 1.5), 0.35, mixed);
    let cap = [top[0], top[1] + 1, top[2]];
    wood.mixed_cluster(c, cap, (1.8, 1.0), 0.3, mixed);
}
