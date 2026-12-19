//! Giant trees, mangrove cathedrals and the world tree.
//!
//! A giant stands on arching roots: its trunk begins a few blocks above the ground, the roots
//! curve from its foot out and down into the ground, and under the trunk a bowl is dug, a small
//! cave to walk into between the roots. A mangrove cathedral lifts its crown on a hall of
//! roots arching from high up its trunk. Crowns are built of limbs with twigs, each twig and
//! limb ending in a leaf cluster: domes (oak, dark oak, pale oak, cherry, the world tree),
//! columns (birch), umbrellas (jungle), forked umbrellas (acacia) and tiered cones (spruce).

use std::f64::consts::{FRAC_PI_2, TAU};

use soulgen_core::block::BlockId;
use soulgen_core::field::{ClimateSample, ColumnSample, WorldModel};
use soulgen_core::object::{Ground, Object, top_block};
use soulgen_core::tree::{Canvas, Layer, Spot};
use soulgen_noise::Lobes;

use super::super::blocks::Wood;
use super::super::shape::{Crown, DIRS, Rng, X, Y, Z, f, litter, opposite, round, vines};
use super::{ANCHOR_FIELDS, Blocks, Params, Role, centre, chance, extent};
use crate::wonders::Wonder;

/// Most leaf clusters a crown records for its decorations.
const CLUSTERS: usize = 256;
/// The golden angle: limbs turned by it spread evenly around the trunk.
const GOLDEN: f64 = 2.399_963_229_728_653;
/// Blocks between a crown's limbs and the edge of the wonder's footprint: a twig and a cluster.
const CROWN_MARGIN: i32 = 7;
/// Blocks the ground under a root may lie below the giant's anchor: deeper, the root ends, so
/// it stays within the giant's extent.
const DEEPEST_ROOT: i32 = 12;
/// How far a trunk's buttresses and dents reach out and in, a share of its radius.
const BUTTRESS: f64 = 0.2;
/// How far the forest floor around a giant swings in and out, a share of its radius.
const COVER_SWING: f64 = 0.3;

/// The kinds of giant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Species {
    Oak,
    SwampOak,
    Birch,
    Spruce,
    Jungle,
    Acacia,
    DarkOak,
    PaleOak,
    Cherry,
    Mangrove,
    World,
}

/// The form of a crown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Dome,
    Column,
    Umbrella,
    Fork,
    Cone,
}

/// How a species' giants look.
#[derive(Debug, Clone, Copy)]
struct Look {
    shape: Shape,
    /// Trunk radius per block of height.
    trunk: f64,
    /// Where the crown begins, as a share of the height.
    crown: f64,
    /// How far the crown reaches, as a share of the height.
    reach: f64,
    /// Horizontal and vertical radius of its leaf clusters.
    leaves: (f64, f64),
}

impl Species {
    pub(super) const ALL: [Self; 11] = [
        Self::Oak,
        Self::SwampOak,
        Self::Birch,
        Self::Spruce,
        Self::Jungle,
        Self::Acacia,
        Self::DarkOak,
        Self::PaleOak,
        Self::Cherry,
        Self::Mangrove,
        Self::World,
    ];

    /// Its logs and leaves.
    pub(super) const fn wood(self) -> (&'static str, &'static str) {
        match self {
            Self::Oak | Self::SwampOak | Self::World => ("oak", "oak"),
            Self::Birch => ("birch", "birch"),
            Self::Spruce => ("spruce", "spruce"),
            Self::Jungle => ("jungle", "jungle"),
            Self::Acacia => ("acacia", "acacia"),
            Self::DarkOak => ("dark_oak", "dark_oak"),
            Self::PaleOak => ("pale_oak", "pale_oak"),
            Self::Cherry => ("cherry", "cherry"),
            Self::Mangrove => ("mangrove", "mangrove"),
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    const fn look(self) -> Look {
        let (shape, trunk, crown, reach, leaves) = match self {
            Self::Oak | Self::SwampOak => (Shape::Dome, 0.075, 0.4, 0.45, (3.8, 2.4)),
            Self::Birch => (Shape::Column, 0.06, 0.55, 0.22, (3.0, 2.6)),
            Self::Spruce => (Shape::Cone, 0.065, 0.2, 0.28, (2.8, 1.6)),
            Self::Jungle => (Shape::Umbrella, 0.07, 0.7, 0.36, (4.0, 1.9)),
            Self::Acacia => (Shape::Fork, 0.06, 0.45, 0.4, (4.0, 1.6)),
            Self::DarkOak | Self::PaleOak => (Shape::Dome, 0.09, 0.35, 0.42, (3.8, 2.6)),
            Self::Cherry => (Shape::Dome, 0.065, 0.4, 0.45, (4.0, 2.2)),
            Self::Mangrove => (Shape::Umbrella, 0.045, 0.6, 0.42, (3.8, 2.0)),
            Self::World => (Shape::Dome, 0.065, 0.35, 0.45, (4.0, 2.6)),
        };
        Look {
            shape,
            trunk,
            crown,
            reach,
            leaves,
        }
    }

    /// The giant of a climate, by Vanilla's biome table: the tree type of the biome there.
    fn of(c: &ClimateSample) -> Self {
        let (t, h) = (c.temperature, c.humidity);
        if c.erosion > 0.55 {
            return if t >= 0.2 {
                Self::Mangrove
            } else if t >= -0.45 {
                Self::SwampOak
            } else {
                Self::Spruce
            };
        }
        if t < -0.45 || (t < -0.15 && h >= 0.1) {
            Self::Spruce
        } else if t < -0.15 {
            Self::Oak
        } else if t < 0.2 {
            match h {
                h if h >= 0.3 && c.ridges > 0.0 => Self::PaleOak,
                h if h >= 0.3 => Self::DarkOak,
                h if h >= 0.1 => Self::Birch,
                h if h >= -0.35 => Self::Oak,
                _ => Self::Cherry,
            }
        } else if h >= 0.1 {
            Self::Jungle
        } else if h >= -0.1 {
            Self::Oak
        } else {
            Self::Acacia
        }
    }
}

/// The object of the giant tree (or the world tree) of wonder `w`.
pub(super) fn objects(
    w: &Wonder,
    world: bool,
    model: &dyn WorldModel,
    found: &mut dyn FnMut(Object),
) {
    let mut sample = [ColumnSample::default()];
    model.sample(&[[w.x, w.z]], ANCHOR_FIELDS, &mut sample);
    let [column] = sample;
    let species = if world {
        Species::World
    } else {
        Species::of(&column.climate)
    };
    let ground = top_block(model, w.x, w.z);
    found(Object {
        extent: extent((w.x, w.z), w.radius, (ground - 16, ground + w.size + 8)),
        seed: w.seed,
        params: Params {
            role: Role::Tree,
            variant: species.index(),
            height: w.size,
            ground,
        }
        .encode(),
    });
}

/// Draws the giant tree `o` on the ground of `model`.
pub(super) fn draw(
    b: &Blocks,
    model: &dyn WorldModel,
    o: &Object,
    p: Params,
    (ground, c): (&Ground<'_>, &mut Canvas<'_, '_>),
) {
    let species = Species::ALL.get(p.variant).copied().unwrap_or(Species::Oak);
    let Some(wood) = b.woods.get(species.index()) else {
        return;
    };
    let look = species.look();
    let (x, z) = centre(o);
    let h = f(p.height);
    let rt = match species {
        Species::World => (h * look.trunk).clamp(5.0, 8.0),
        Species::Mangrove => (h * look.trunk).clamp(1.5, 2.6),
        _ => (h * look.trunk).clamp(2.5, 4.5),
    };
    let footprint = (o.extent.max[0] - o.extent.min[0]) / 2;
    let mut g = Giant {
        b,
        model,
        wood,
        species,
        look,
        x,
        z,
        g: p.ground,
        h,
        rt,
        reach: (h * look.reach).min(f(footprint - CROWN_MARGIN)).max(5.0),
        seed: o.seed,
        lobes: Lobes::new(o.seed ^ 0xb077, 3, 6),
        trunk: (p.ground, p.ground),
    };
    let mut rng = Rng::new(o.seed);
    let bottom = if species == Species::Mangrove {
        g.cathedral(c, &mut rng)
    } else {
        g.root_cave(c, ground, &mut rng)
    };
    let mut crown = Crown::<CLUSTERS>::default();
    g.crown(c, &mut crown, &mut rng, bottom);
    g.decorate(c, &crown, &mut rng);
}

/// One giant being drawn.
#[derive(Debug)]
struct Giant<'a> {
    b: &'a Blocks,
    /// The ground its roots creep over.
    model: &'a dyn WorldModel,
    wood: &'a Wood,
    species: Species,
    look: Look,
    x: i32,
    z: i32,
    /// The top ground block at the trunk.
    g: i32,
    h: f64,
    /// The trunk's radius at its foot.
    rt: f64,
    /// How far its limbs reach from the trunk.
    reach: f64,
    seed: u64,
    /// The random buttresses of its trunk.
    lobes: Lobes,
    /// The lowest and highest block of the trunk.
    trunk: (i32, i32),
}

/// What the limbs of a crown look like.
#[derive(Debug, Clone, Copy)]
struct Limbs {
    /// The trunk axis they start from.
    from: [f64; 2],
    /// The heights they start at.
    low: i32,
    high: i32,
    count: i32,
    reach: f64,
    /// How much they rise per block of length.
    rise: (f64, f64),
    /// How much shorter the highest limbs are than the lowest.
    shrink: f64,
    /// Blocks of limb per twig.
    twig_every: f64,
}

impl Giant<'_> {
    /// Leaves of the world tree are mixed with blossoming azalea.
    fn leaf_mix(&self) -> (&Wood, f64) {
        if self.species == Species::World {
            (&self.b.blossom, 0.3)
        } else {
            (self.wood, 0.0)
        }
    }

    /// The trunk's radius at `y`: tapering upwards, flared at the foot.
    fn radius(&self, y: i32) -> f64 {
        let (low, high) = self.trunk;
        let t = f(y - low) / f((high - low).max(1));
        let flare = (1.0 - f(y - low) / 4.0).max(0.0) * 0.8;
        self.rt * (1.0 - 0.45 * t.clamp(0.0, 1.0)) + flare
    }

    /// How far `(dx, dz)` lies from the trunk's axis, measured against its round radius: the
    /// trunk's buttresses reach out and its dents in by up to [`BUTTRESS`].
    fn trunk_distance(&self, dx: i32, dz: i32) -> f64 {
        let (fx, fz) = (f(dx), f(dz));
        fx.hypot(fz) / (1.0 + BUTTRESS * self.lobes.towards(fx, fz))
    }

    /// Blocks from the axis the trunk reaches at most.
    fn trunk_reach(&self) -> i32 {
        round(((self.rt + 0.8) * (1.0 + BUTTRESS)).ceil())
    }

    /// The trunk from `low` to `high`.
    fn draw_trunk(&mut self, c: &mut Canvas<'_, '_>, (low, high): (i32, i32)) {
        self.trunk = (low, high);
        let k = self.trunk_reach();
        let [x0, z0, x1, z1] = c.clip();
        for dz in -k..=k {
            for dx in -k..=k {
                let (bx, bz) = (self.x + dx, self.z + dz);
                if bx < x0 || bx > x1 || bz < z0 || bz > z1 {
                    continue;
                }
                let d = self.trunk_distance(dx, dz);
                for y in low..=high {
                    if d > self.radius(y) {
                        break;
                    }
                    self.wood.log(c, [bx, y, bz], Y);
                }
            }
        }
    }

    /// The roots and the cave under a giant; returns the trunk's lowest block.
    fn root_cave(&self, c: &mut Canvas<'_, '_>, ground: &Ground<'_>, rng: &mut Rng) -> i32 {
        let arch = round(self.rt * 0.9 + 1.0).max(3);
        let bottom = self.g + 1 + arch;
        self.cave(c, ground, bottom);
        let k = round(4.0 + self.rt / 1.5);
        let start = rng.range(0.0, TAU);
        for i in 0..k {
            let angle = start + TAU * f(i) / f(k) + rng.range(-0.25, 0.25);
            let length = f(arch) * rng.range(1.1, 1.6) + 1.0;
            let thick = rng.range(1.0, 1.4) * (self.rt / 3.5).clamp(0.8, 1.6);
            self.root(c, angle, bottom + 1, (length, thick));
        }
        bottom
    }

    /// The bowl dug under the trunk, its floor rooted dirt and moss, hanging roots under the
    /// trunk; `bottom` is the trunk's lowest block. Columns under water stay.
    fn cave(&self, c: &mut Canvas<'_, '_>, ground: &Ground<'_>, bottom: i32) {
        let rc = self.rt + 1.0;
        let deep = self.rt * 0.6 + 1.5;
        let k = round(rc.ceil());
        let b = self.b;
        for dz in -k..=k {
            for dx in -k..=k {
                let (x, z) = (self.x + dx, self.z + dz);
                let d = f(dx).hypot(f(dz));
                let (Some(height), Some(water)) = (ground.height(x, z), ground.water_level(x, z))
                else {
                    continue;
                };
                if d > rc || water > height - 1.0 {
                    continue;
                }
                let depth = round(deep * (1.0 - (d / rc).powi(2))).max(1);
                let top = round(f64::from(height).ceil()) - 1;
                let floor = self.g.min(top) - depth;
                for y in floor + 1..bottom {
                    c.place(x, y, z, b.air, Layer::Carve);
                    c.place(x, y, z, b.air, Layer::Clear);
                }
                c.place(x, floor, z, b.rooted_dirt, Layer::Ground);
                if chance(self.seed, x, floor + 1, z) < 0.35 {
                    c.place(x, floor + 1, z, b.decor.moss_carpet, Layer::Decor);
                }
                if d < self.rt - 0.3 && chance(self.seed ^ 1, x, bottom, z) < 0.4 {
                    c.place(x, bottom - 1, z, b.decor.hanging_roots, Layer::Decor);
                }
            }
        }
    }

    /// A root from the trunk's foot at `y_top` out along `angle`, `length` blocks from the
    /// trunk's edge and `thick` blocks in radius at the trunk: it arches down into the ground
    /// and creeps along it as the terrain has it, down slopes and over bumps, its end buried.
    /// Where the ground falls away more than [`DEEPEST_ROOT`] blocks below the trunk, it ends
    /// reaching down to the ground. Roots wholly outside the canvas's clip are skipped.
    fn root(&self, c: &mut Canvas<'_, '_>, angle: f64, y_top: i32, (length, thick): (f64, f64)) {
        let (dx, dz) = (angle.cos(), angle.sin());
        let start = self.rt - 0.5;
        let end = [dx, dz].map(|d| d * (start + length));
        let margin = thick + 2.0;
        let [x0, z0, x1, z1] = c.clip().map(f);
        let (x, z) = (f(self.x), f(self.z));
        if x + end[0].min(0.0) - margin > x1
            || x + end[0].max(0.0) + margin < x0
            || z + end[1].min(0.0) - margin > z1
            || z + end[1].max(0.0) + margin < z0
        {
            return;
        }
        let drop = f(y_top - self.g + 1);
        let steps = round((length + drop) * 1.5).max(4);
        let along = if dx.abs() > dz.abs() { X } else { Z };
        let mut column = [i32::MIN; 3];
        let mut last: Option<[i32; 3]> = None;
        for i in 0..=steps {
            let s = f(i) / f(steps);
            let r = start + length * s;
            let (px, pz) = (x + dx * r, z + dz * r);
            let (bx, bz) = (round(px), round(pz));
            if [bx, bz] != [column[0], column[1]] {
                column = [bx, bz, top_block(self.model, bx, bz)];
            }
            let top = column[2];
            if top < self.g - DEEPEST_ROOT {
                break;
            }
            // The arch over flat ground, lifted or lowered with the ground under it once clear
            // of the trunk.
            let follow = (s / 0.3).min(1.0);
            let p = [px, f(y_top) - drop * s * s + f(top - self.g) * follow, pz];
            let at = p.map(round);
            if let Some(prev) = last {
                // Logs in its column between this step and the last, so a root stepping down
                // a slope or up a bump stays whole.
                for y in (at[1].min(prev[1])..=at[1].max(prev[1])).filter(|&y| y != at[1]) {
                    self.wood.log(c, [at[0], y, at[2]], Y);
                }
            }
            ball(
                c,
                self.wood,
                p,
                thick * (1.0 - 0.5 * s),
                if s > 0.6 { Y } else { along },
            );
            if s > 0.85 {
                self.ground_log(c, at);
            }
            last = Some(at);
        }
        let Some(end) = last else {
            return;
        };
        self.ground_log(c, end);
        for y in end[1] - 3..end[1] {
            c.place(end[0], y, end[2], self.b.rooted_dirt, Layer::Root);
        }
    }

    /// Logs down from below `[x, y, z]` to the ground, so a root never ends in the air.
    fn ground_log(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        for k in 1..=12 {
            let spot = c.spot(x, y - k, z);
            if !spot.is_open() {
                break;
            }
            self.wood.log(c, [x, y - k, z], Y);
        }
    }

    /// The roots of a mangrove cathedral, arching from high on the trunk; returns the trunk's
    /// lowest block.
    fn cathedral(&self, c: &mut Canvas<'_, '_>, rng: &mut Rng) -> i32 {
        let hall = round(self.h * 0.28).clamp(7, 16);
        let bottom = self.g + 1 + hall;
        let k = rng.int(10, 15);
        let start = rng.range(0.0, TAU);
        for i in 0..k {
            let angle = start + TAU * f(i) / f(k) + rng.range(-0.15, 0.15);
            let attach = bottom + rng.int(0, 3);
            let length = (f(hall) * rng.range(0.8, 1.2)).min(self.reach);
            let aerial = rng.range(0.35, 0.75);
            self.arch(c, angle, attach, (length, aerial));
        }
        bottom
    }

    /// One arching root of a cathedral: a quarter ellipse from the trunk at `attach` out
    /// `length` blocks and down to the ground, an aerial root dropping from it at the share
    /// `aerial` of its way.
    fn arch(&self, c: &mut Canvas<'_, '_>, angle: f64, attach: i32, (length, aerial): (f64, f64)) {
        let (dx, dz) = (angle.cos(), angle.sin());
        let start = self.rt - 0.3;
        let [fx, fz] =
            [(self.x, dx), (self.z, dz)].map(|(v, d)| round(f(v) + d * (start + length)));
        let foot = top_block(self.model, fx, fz);
        let drop = f(attach - foot.max(self.g - DEEPEST_ROOT) + 1).max(2.0);
        let steps = round((length + drop) * 1.6).max(6);
        let along = if dx.abs() > dz.abs() { X } else { Z };
        let mut dropped = false;
        let mut end = [self.x, attach, self.z];
        for i in 0..=steps {
            let s = f(i) / f(steps);
            let phi = FRAC_PI_2 * s;
            let r = start + length * phi.sin();
            let p = [
                f(self.x) + dx * r,
                f(attach) - drop * (1.0 - phi.cos()),
                f(self.z) + dz * r,
            ];
            end = p.map(round);
            if s < 0.35 {
                ball(c, self.wood, p, 0.9, along);
            } else {
                self.mangrove_root(c, end);
            }
            if !dropped && s >= aerial {
                dropped = true;
                self.drop_roots(c, end);
            }
        }
        self.drop_roots(c, end);
    }

    /// A mangrove root block at `p`, waterlogged in water.
    fn mangrove_root(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        let wet = c.spot(x, y, z) == Spot::Water;
        c.place(x, y, z, self.b.roots[usize::from(wet)], Layer::Log);
    }

    /// Roots down from below `[x, y, z]` through air and water to the ground, the mud there
    /// turned into muddy roots.
    fn drop_roots(&self, c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3]) {
        for k in 1..=24 {
            let spot = c.spot(x, y - k, z);
            if spot == Spot::Mud {
                c.place(x, y - k, z, self.b.muddy_roots, Layer::Ground);
            }
            if !(spot.is_open() || spot == Spot::Water) {
                break;
            }
            self.mangrove_root(c, [x, y - k, z]);
        }
    }

    /// The trunk above `bottom` and the crown.
    fn crown(
        &mut self,
        c: &mut Canvas<'_, '_>,
        crown: &mut Crown<CLUSTERS>,
        rng: &mut Rng,
        bottom: i32,
    ) {
        let y0 = self.g + 1;
        let top = y0 + round(self.h) - 1;
        let base = (y0 + round(self.h * self.look.crown)).max(bottom + 2);
        let n = round(self.h / 10.0);
        let axis = [f(self.x), f(self.z)];
        let reach = self.reach;
        let limbs = move |low, high, count, rise, shrink| Limbs {
            from: axis,
            low,
            high,
            count,
            reach,
            rise,
            shrink,
            twig_every: 4.0,
        };
        match self.look.shape {
            Shape::Dome => {
                self.draw_trunk(c, (bottom, top - 3));
                let spec = if self.species == Species::World {
                    Limbs {
                        twig_every: 3.0,
                        ..limbs(base, top - 4, 8 + 2 * n, (0.2, 0.5), 0.5)
                    }
                } else {
                    limbs(base, top - 4, 6 + n, (0.25, 0.55), 0.6)
                };
                self.limbs(c, crown, rng, spec);
                self.head(c, crown, rng, [self.x, top - 3, self.z]);
            }
            Shape::Column => {
                self.draw_trunk(c, (bottom, top - 1));
                let spec = Limbs {
                    twig_every: 3.5,
                    ..limbs(base, top - 3, 10 + n, (0.3, 0.7), 0.3)
                };
                self.limbs(c, crown, rng, spec);
                self.head(c, crown, rng, [self.x, top - 1, self.z]);
            }
            Shape::Umbrella => {
                self.draw_trunk(c, (bottom, top - 2));
                let spec = limbs(base, top - 3, 7 + n, (0.1, 0.3), 0.2);
                self.limbs(c, crown, rng, spec);
                self.head(c, crown, rng, [self.x, top - 2, self.z]);
            }
            Shape::Fork => self.fork(c, crown, rng, (bottom, base, top)),
            Shape::Cone => {
                self.draw_trunk(c, (bottom, top));
                self.cone(c, crown, rng, (base, top));
            }
        }
    }

    /// Limbs around the trunk, each with twigs and a cluster at every tip.
    fn limbs(&self, c: &mut Canvas<'_, '_>, crown: &mut Crown<CLUSTERS>, rng: &mut Rng, l: Limbs) {
        let start = rng.range(0.0, TAU);
        let (mix, share) = self.leaf_mix();
        let (rh, rv) = self.look.leaves;
        for i in 0..l.count {
            let u = (f(i) + rng.unit()) / f(l.count);
            let y = f(l.low) + f(l.high - l.low) * u;
            let angle = start + GOLDEN * f(i) + rng.range(-0.3, 0.3);
            let length = l.reach * rng.range(0.75, 1.0) * (1.0 - l.shrink * u * u);
            let rise = length * rng.range(l.rise.0, l.rise.1);
            let from = [l.from[0], y, l.from[1]];
            let to = [
                from[0] + angle.cos() * length,
                y + rise,
                from[2] + angle.sin() * length,
            ];
            let thick = (self.rt * 0.4 * (1.0 - 0.5 * u)).clamp(0.5, 2.2);
            let tip = limb(c, self.wood, from, to, (thick, 0.5));
            let twigs = round((length * 0.65 / l.twig_every).ceil()).max(1);
            for j in 0..twigs {
                let s = 0.35 + 0.65 * (f(j) + 0.5) / f(twigs);
                let (at, log) = on_limb(from, to, s);
                let radii = (rng.range(rh - 0.8, rh - 0.3), rng.range(rv - 0.4, rv));
                crown.mixed(self.wood, c, log, radii, (rng.next(), mix, share));
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let ta = angle + side * rng.range(0.6, 1.3);
                let tl = rng.range(2.0, 4.5);
                let end = [
                    at[0] + ta.cos() * tl,
                    at[1] + rng.range(0.5, 2.5),
                    at[2] + ta.sin() * tl,
                ];
                let twig = limb(c, self.wood, at, end, (0.5, 0.5));
                let radii = (rng.range(rh - 0.5, rh), rng.range(rv - 0.3, rv));
                crown.mixed(self.wood, c, twig, radii, (rng.next(), mix, share));
            }
            let radii = (rh, rv);
            crown.mixed(self.wood, c, tip, radii, (rng.next(), mix, share));
        }
    }

    /// The head of a crown: short limbs up and out from the trunk's top at `at`, and a cluster
    /// above it.
    fn head(
        &self,
        c: &mut Canvas<'_, '_>,
        crown: &mut Crown<CLUSTERS>,
        rng: &mut Rng,
        at: [i32; 3],
    ) {
        let (mix, share) = self.leaf_mix();
        let (rh, rv) = self.look.leaves;
        let from = at.map(f);
        let start = rng.range(0.0, TAU);
        for i in 0..4 {
            let angle = start + TAU * f(i) / 4.0;
            let to = [
                from[0] + angle.cos() * 3.0,
                from[1] + rng.range(2.0, 4.0),
                from[2] + angle.sin() * 3.0,
            ];
            let tip = limb(c, self.wood, from, to, (0.6, 0.5));
            crown.mixed(self.wood, c, tip, (rh, rv), (rng.next(), mix, share));
        }
        let tip = limb(
            c,
            self.wood,
            from,
            [from[0], from[1] + 2.0, from[2]],
            (0.5, 0.5),
        );
        crown.mixed(self.wood, c, tip, (rh, rv + 0.5), (rng.next(), mix, share));
    }

    /// An acacia's crown: two or three leaning trunks forking from the main one, each with a
    /// flat crown of its own.
    fn fork(
        &mut self,
        c: &mut Canvas<'_, '_>,
        crown: &mut Crown<CLUSTERS>,
        rng: &mut Rng,
        (bottom, base, top): (i32, i32, i32),
    ) {
        self.draw_trunk(c, (bottom, base));
        let forks = rng.int(2, 3);
        let start = rng.range(0.0, TAU);
        let from = [f(self.x), f(base), f(self.z)];
        for i in 0..forks {
            let angle = start + TAU * f(i) / f(forks) + rng.range(-0.4, 0.4);
            let out = self.reach * rng.range(0.3, 0.45);
            let high = top - rng.int(1, 4);
            let to = [
                from[0] + angle.cos() * out,
                f(high),
                from[2] + angle.sin() * out,
            ];
            let thick = (self.rt * 0.6).clamp(0.8, 2.0);
            let head = limb(c, self.wood, from, to, (thick, 0.8));
            let spec = Limbs {
                from: [f(head[0]), f(head[2])],
                low: head[1] - 1,
                high: head[1],
                count: rng.int(4, 6),
                reach: self.reach * 0.6,
                rise: (0.05, 0.2),
                shrink: 0.0,
                twig_every: 4.0,
            };
            self.limbs(c, crown, rng, spec);
            let (rh, rv) = self.look.leaves;
            crown.cluster(self.wood, c, head, (rh, rv), rng.next());
        }
    }

    /// A spruce's crown: tiers of branches, longest at the bottom, clusters along them, and a
    /// spire of leaves on top.
    fn cone(
        &self,
        c: &mut Canvas<'_, '_>,
        crown: &mut Crown<CLUSTERS>,
        rng: &mut Rng,
        (base, top): (i32, i32),
    ) {
        let (rh, rv) = self.look.leaves;
        let mut y = top - 3;
        while y >= base {
            let u = f(top - y) / f((top - base).max(1));
            let length = self.reach * u.powf(0.85) + 1.5;
            let m = 5 + round(u * 3.0);
            let start = rng.range(0.0, TAU);
            let thick = if u > 0.5 {
                (self.rt * 0.25).clamp(0.5, 1.2)
            } else {
                0.5
            };
            for i in 0..m {
                let angle = start + TAU * f(i) / f(m) + rng.range(-0.2, 0.2);
                let pieces = round((length / 3.0).ceil()).max(1);
                let mut from = [f(self.x), f(y), f(self.z)];
                for j in 1..=pieces {
                    let r = length * f(j) / f(pieces);
                    let to = [
                        f(self.x) + angle.cos() * r,
                        f(y) - r * 0.15,
                        f(self.z) + angle.sin() * r,
                    ];
                    let tip = limb(c, self.wood, from, to, (thick, 0.5));
                    let radii = (rng.range(rh - 0.4, rh), rv);
                    crown.cluster(self.wood, c, tip, radii, rng.next());
                    from = to;
                }
            }
            y -= 3 + i32::from(rng.chance(0.3));
        }
        let from = [f(self.x), f(top), f(self.z)];
        let tip = limb(
            c,
            self.wood,
            from,
            [from[0], from[1] + 2.0, from[2]],
            (0.5, 0.5),
        );
        crown.cluster(self.wood, c, tip, (2.2, 3.0), rng.next());
    }

    /// Vines, cocoa, nests, moss and the like, by species, and the ground around the trunk.
    fn decorate(&self, c: &mut Canvas<'_, '_>, crown: &Crown<CLUSTERS>, rng: &mut Rng) {
        let d = &self.b.decor;
        let (low, high) = self.trunk;
        match self.species {
            Species::Jungle => {
                vines(c, d, crown, rng, (60, 8));
                self.rim(c, (low, high), (0.12, 0.04), |side| {
                    (d.vine[side], d.cocoa[side][2])
                });
            }
            Species::SwampOak => vines(c, d, crown, rng, (60, 6)),
            Species::Mangrove => {
                vines(c, d, crown, rng, (30, 5));
                under(c, crown, rng, (60, 1), |_| [d.propagule[4], d.propagule[4]]);
            }
            Species::PaleOak => {
                under(c, crown, rng, (50, 5), |_| d.pale_hanging_moss);
            }
            Species::World => {
                vines(c, d, crown, rng, (80, 8));
                let glow = self.b.glow;
                under(c, crown, rng, (120, 9), |h| {
                    let berries = usize::from(hash_bit(h));
                    [glow[1][berries], glow[0][berries]]
                });
                self.rim(c, (low, high), (0.1, 0.0), |side| {
                    (d.vine[side], d.vine[side])
                });
            }
            Species::Oak | Species::Birch | Species::Cherry => {
                if rng.chance(0.6) {
                    self.bee_nest(c, rng);
                }
            }
            Species::Spruce | Species::Acacia | Species::DarkOak => {}
        }
        if matches!(
            self.species,
            Species::Oak | Species::DarkOak | Species::World
        ) {
            let at = [self.x, self.g + 1, self.z];
            litter(c, d, at, self.reach, 60, rng);
        }
        self.cover(c);
    }

    /// Blocks on the sides of the trunk from `low` to `high`: `pick` gives for the side their
    /// log is on the block and its alternative, placed with chances `p.0` and `p.1`.
    fn rim(
        &self,
        c: &mut Canvas<'_, '_>,
        (low, high): (i32, i32),
        p: (f64, f64),
        pick: impl Fn(usize) -> (BlockId, BlockId),
    ) {
        let k = self.trunk_reach();
        let [x0, z0, x1, z1] = c.clip();
        for dz in -k - 1..=k + 1 {
            for dx in -k - 1..=k + 1 {
                let (x, z) = (self.x + dx, self.z + dz);
                if x < x0 || x > x1 || z < z0 || z > z1 {
                    continue;
                }
                let d = self.trunk_distance(dx, dz);
                for y in low..=high {
                    let r = self.radius(y);
                    if d <= r || d > r + 1.5 {
                        continue;
                    }
                    let draw = chance(self.seed ^ 2, x, y, z);
                    let Some(side) = DIRS
                        .iter()
                        .position(|[ex, ez]| self.trunk_distance(dx - ex, dz - ez) <= r)
                    else {
                        continue;
                    };
                    let (first, second) = pick(opposite(side));
                    let block = if draw < p.0 {
                        first
                    } else if draw < p.0 + p.1 {
                        second
                    } else {
                        continue;
                    };
                    c.place(x, y, z, block, Layer::Decor);
                }
            }
        }
    }

    /// A bee nest on the trunk just below the crown.
    fn bee_nest(&self, c: &mut Canvas<'_, '_>, rng: &mut Rng) {
        let side = rng.below(4);
        let [dx, dz] = DIRS[side];
        let y = self.trunk.1 - round(self.h * 0.15);
        // The first block beside the trunk on that side.
        let r = self.radius(y);
        let mut k = 1;
        while k < self.trunk_reach() + 1 && self.trunk_distance(dx * k, dz * k) <= r {
            k += 1;
        }
        c.place(
            self.x + dx * k,
            y,
            self.z + dz * k,
            self.b.decor.bee_nest[side],
            Layer::Decor,
        );
    }

    /// The ground around the trunk: the species' forest floor thinning outwards.
    fn cover(&self, c: &mut Canvas<'_, '_>) {
        let b = self.b;
        let (cover, carpet) = match self.species {
            Species::Spruce | Species::DarkOak => (b.podzol, None),
            Species::PaleOak => (b.pale_moss, Some(b.decor.pale_moss_carpet)),
            Species::Acacia => (b.coarse_dirt, None),
            Species::Mangrove => return,
            _ => (b.moss, Some(b.decor.moss_carpet)),
        };
        let radius = self.rt + 6.0;
        let k = round((radius * (1.0 + COVER_SWING)).ceil());
        let lobes = Lobes::new(self.seed ^ 0xc0e7, 2, 5);
        let [x0, z0, x1, z1] = c.clip();
        for dz in -k..=k {
            for dx in -k..=k {
                let (x, z) = (self.x + dx, self.z + dz);
                let (fx, fz) = (f(dx), f(dz));
                let d = fx.hypot(fz) / (radius * (1.0 + COVER_SWING * lobes.towards(fx, fz)));
                if x < x0 || x > x1 || z < z0 || z > z1 || d > 1.0 {
                    continue;
                }
                if chance(self.seed ^ 3, x, 0, z) >= 0.7 * (1.0 - d * d) {
                    continue;
                }
                if let Some((y, Spot::Soil)) = c.ground(x, z, self.g + 6, self.g - 6) {
                    c.place(x, y, z, cover, Layer::Ground);
                    if let Some(carpet) = carpet
                        && chance(self.seed ^ 4, x, y, z) < 0.3
                    {
                        c.place(x, y + 1, z, carpet, Layer::Decor);
                    }
                }
            }
        }
    }
}

/// Strands hanging from the undersides of `count` random clusters, each up to `len`
/// blocks: `blocks` of a strand's hash gives its tip and the blocks above it.
fn under(
    c: &mut Canvas<'_, '_>,
    crown: &Crown<CLUSTERS>,
    rng: &mut Rng,
    (count, len): (i32, i32),
    blocks: impl Fn(u64) -> [BlockId; 2],
) {
    for _ in 0..count {
        let length = rng.int(1, len);
        let draw = rng.next();
        if let Some((p, _)) = crown.below(rng) {
            strand(c, p, length, blocks(draw));
        }
    }
}

/// Whether bit 0 of `h` is set.
const fn hash_bit(h: u64) -> bool {
    h & 1 == 1
}

/// A strand hanging from `top` down through open space, at most `len` blocks: its tip
/// `blocks[0]` at the lowest, `blocks[1]` above.
fn strand(c: &mut Canvas<'_, '_>, [x, y, z]: [i32; 3], len: i32, blocks: [BlockId; 2]) {
    let mut n = 0;
    while n < len && c.spot(x, y - n, z) == Spot::Air {
        n += 1;
    }
    for i in 0..n {
        let block = if i == n - 1 { blocks[0] } else { blocks[1] };
        c.place(x, y - i, z, block, Layer::Decor);
    }
}

/// Logs from `from` to `to`, `r.0` blocks in radius at the start and `r.1` at the end (below
/// 0.75 a single log), along the axis the line runs most; returns its end. Lines wholly
/// outside the canvas's clip are skipped.
fn limb(
    c: &mut Canvas<'_, '_>,
    wood: &Wood,
    from: [f64; 3],
    to: [f64; 3],
    (r0, r1): (f64, f64),
) -> [i32; 3] {
    let end = to.map(round);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let margin = r0.max(r1) + 1.0;
    let [x0, z0, x1, z1] = c.clip().map(f);
    if from[0].min(to[0]) - margin > x1
        || from[0].max(to[0]) + margin < x0
        || from[2].min(to[2]) - margin > z1
        || from[2].max(to[2]) + margin < z0
    {
        return end;
    }
    let (ax, ay, az) = (d[0].abs(), d[1].abs(), d[2].abs());
    let axis = if ay >= ax && ay >= az {
        Y
    } else if ax >= az {
        X
    } else {
        Z
    };
    let steps = round(ax.max(ay).max(az)).max(1);
    for i in 0..=steps {
        let t = f(i) / f(steps);
        let p = [0, 1, 2].map(|k| from[k] + d[k] * t);
        ball(c, wood, p, r0 + (r1 - r0) * t, axis);
    }
    end
}

/// The point at the share `s` of the way from `from` to `to` that [`limb`] places a log at,
/// as a position and as that block.
fn on_limb(from: [f64; 3], to: [f64; 3], s: f64) -> ([f64; 3], [i32; 3]) {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let steps = round(d[0].abs().max(d[1].abs()).max(d[2].abs())).max(1);
    let t = f(round(s * f(steps))) / f(steps);
    let p = [0, 1, 2].map(|k| from[k] + d[k] * t);
    (p, p.map(round))
}

/// A ball of logs along `axis` of radius `r` around `p` (a single log below 0.75).
fn ball(c: &mut Canvas<'_, '_>, wood: &Wood, p: [f64; 3], r: f64, axis: usize) {
    let centre = p.map(round);
    if r < 0.75 {
        wood.log(c, centre, axis);
        return;
    }
    let k = round(r.ceil());
    let limit = r * r + 0.25;
    for dy in -k..=k {
        for dz in -k..=k {
            for dx in -k..=k {
                if f(dx * dx + dy * dy + dz * dz) <= limit {
                    wood.log(c, [centre[0] + dx, centre[1] + dy, centre[2] + dz], axis);
                }
            }
        }
    }
}
