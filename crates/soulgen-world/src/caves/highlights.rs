//! The caverns of crystals, glow, lava and steam (`docs/design/caves.md`, C13–C16): their
//! shapes. What lines and fills them comes in the populate step ([`crate::cave_wonders`]).
//!
//! - **Crystal caverns**, **glow caverns** and **steam grottos** are great halls with their
//!   approach (`caverns::build_hall`): reachable on foot, their columns, bridges and terraces
//!   as the great halls draw them; steam grottos always step down in terraces.
//! - **Lava lakes** are such halls deep down (or anywhere in volcanic provinces) whose floor
//!   sinks into a ragged basin; the lake's surface lies at least two blocks below every rim
//!   ([`RIM`]), so the lava never runs out of it.
//! - **Magma chambers** are closed halls in volcanic provinces: no passage leads in, the floor
//!   is one lava lake. Only they get lava falls (in the populate step).

use std::f64::consts::TAU;
use std::sync::Arc;

use soulgen_core::cave::{
    CaveKind, CaveLayer, CaveTier, Cavern, CavernShape, Character, Fall, Opening, ProvinceMix,
};
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_noise::Lobes;

use super::caverns::{
    Box3, Hall, HallVariant, Part, ROCK, Shape, Site, between, build_hall, noise2, sub, turn, unit,
};
use super::kinds::{self, Profile};

/// How far an approach reaches beyond a hall's radius (as for the great halls).
const APPROACH_REACH: i32 = 400;
/// Blocks the lake's surface lies below the lowest rim of its basin.
pub(crate) const RIM: f64 = 2.0;
/// How far above its planned depth a lava lake's hall may rise outside volcanic provinces
/// (under high ground the great halls lift their floor so their approach reaches the surface).
const LAVA_RISE: f64 = 24.0;
/// Rock a magma chamber keeps above its ceiling.
const CHAMBER_ROOF: f64 = 24.0;
/// Points on a basin's rim probed for its lowest floor.
const RIM_POINTS: u32 = 24;

/// What a kind's cavern is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    /// A great hall the populate step lines with crystals.
    Crystal,
    /// A great hall the populate step lights.
    Glow,
    /// A great hall with sinter pools.
    Steam,
    /// A great hall with a lava basin.
    Lava,
    /// A closed hall over one lava lake.
    Magma,
}

/// One kind of these caverns: its profile in the plan and its body.
#[derive(Debug)]
pub(in crate::caves) struct HighlightKind {
    profile: Profile,
    body: Body,
}

/// C16.
pub(in crate::caves) const CRYSTAL_CAVERNS: HighlightKind = HighlightKind {
    profile: kinds::CRYSTAL_CAVERNS,
    body: Body::Crystal,
};
/// C15.
pub(in crate::caves) const GLOW_CAVERNS: HighlightKind = HighlightKind {
    profile: kinds::GLOW_CAVERNS,
    body: Body::Glow,
};
/// C14.
pub(in crate::caves) const STEAM_GROTTOS: HighlightKind = HighlightKind {
    profile: kinds::STEAM_GROTTOS,
    body: Body::Steam,
};
/// C13: lava lakes.
pub(in crate::caves) const LAVA_LAKES: HighlightKind = HighlightKind {
    profile: kinds::LAVA_LAKES,
    body: Body::Lava,
};
/// C13: magma chambers.
pub(in crate::caves) const MAGMA_CHAMBERS: HighlightKind = HighlightKind {
    profile: kinds::MAGMA_CHAMBERS,
    body: Body::Magma,
};

impl CaveKind for HighlightKind {
    fn name(&self) -> &str {
        self.profile.name()
    }

    fn tier(&self) -> CaveTier {
        self.profile.tier()
    }

    fn fantasy(&self) -> bool {
        self.profile.fantasy()
    }

    fn sizes(&self) -> (i32, i32) {
        self.profile.sizes()
    }

    fn layers(&self) -> &[CaveLayer] {
        self.profile.layers()
    }

    fn weight(&self, mix: &ProvinceMix, column: &ColumnSample, landform: Option<&str>) -> f64 {
        self.profile.weight(mix, column, landform)
    }

    fn extent(&self, size: i32) -> (i32, i32) {
        self.profile.extent(size)
    }

    fn reach(&self) -> i32 {
        match self.body {
            Body::Magma => 0,
            _ => APPROACH_REACH,
        }
    }

    fn build(&self, cavern: &Cavern, model: &dyn WorldModel) -> Option<Arc<dyn CavernShape>> {
        let site = Site {
            x: f64::from(cavern.x),
            z: f64::from(cavern.z),
            y: f64::from(cavern.y),
            size: f64::from(cavern.size),
            seed: cavern.seed,
        };
        match self.body {
            Body::Crystal | Body::Glow => Some(Arc::new(build_hall(&site, model, None)?)),
            // Sinter steps down terraces best.
            Body::Steam => Some(Arc::new(build_hall(
                &site,
                model,
                Some(HallVariant::Terraced),
            )?)),
            Body::Lava => {
                // A bridge or columns over the lake, never terraces that would cut its rim.
                let variant = if unit(cavern.seed, 0x1a5b) < 0.5 {
                    HallVariant::Bridge
                } else {
                    HallVariant::Columns
                };
                let shape = build_hall(&site, model, Some(variant))?;
                let hall = main_hall(&shape)?;
                let volcanic = cavern.character == Character::Volcanic;
                if !volcanic && hall.floor() > site.y + LAVA_RISE {
                    return None;
                }
                let basin = Basin::new(hall, 0.3, 0.55, sub(cavern.seed, 0x1a5a))?;
                Some(Arc::new(Lake::lava(shape, basin)))
            }
            Body::Magma => magma_chamber(&site, model).map(|l| Arc::new(l) as Arc<dyn CavernShape>),
        }
    }
}

/// The hall of a shape built as a great hall.
pub(in crate::caves) fn main_hall(shape: &Shape) -> Option<&Hall> {
    shape.parts().find_map(|p| match p {
        Part::Hall(h) => Some(h),
        _ => None,
    })
}

/// A closed hall at `site` whose floor is one lava lake; `None` where the ground leaves too
/// little rock above it.
fn magma_chamber(site: &Site, model: &dyn WorldModel) -> Option<Lake> {
    let seed = site.seed;
    let height = (site.size * between(seed, 1, 0.35, 0.55)).clamp(14.0, 36.0);
    let variant = if unit(seed, 2) < 0.5 {
        HallVariant::Plain
    } else {
        HallVariant::Columns
    };
    let hall = Hall::new(
        [site.x, site.z],
        site.y,
        site.size,
        height,
        variant,
        sub(seed, 3),
    );
    let mut ground = [ColumnSample::default()];
    let at = [block(site.x.round()), block(site.z.round())];
    model.sample(&[at], FieldSet::of(&[Field::Height]), &mut ground);
    if hall.bounds().max[1] + CHAMBER_ROOF > f64::from(ground[0].height) {
        return None;
    }
    let basin = Basin::new(&hall, 0.55, 0.8, sub(seed, 4))?;
    Some(Lake::lava(
        Shape::new(vec![Part::Hall(hall)], Vec::new()),
        basin,
    ))
}

/// A ragged basin sunk into a hall's floor, holding a lake up to `level`.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::caves) struct Basin {
    centre: [f64; 2],
    /// Half its length and width.
    radii: [f64; 2],
    /// Cosine and sine of its orientation.
    turn: (f64, f64),
    lobes: Lobes,
    /// Y of the lake's surface block.
    level: f64,
    /// The most blocks the lake is deep below its surface.
    depth: f64,
    /// How steeply its sides fall: blocks of depth per block in from its outline, as a share
    /// of its width.
    wall: f64,
    /// An island rising out of the lake: its middle, radius and top above the surface.
    island: Option<([f64; 2], f64, f64)>,
    seed: u64,
}

impl Basin {
    /// A basin in `hall` between `low` and `high` of its width across, drawn from `seed`;
    /// `None` if the hall's floor does not close around it.
    pub(in crate::caves) fn new(hall: &Hall, low: f64, high: f64, seed: u64) -> Option<Self> {
        let [a, b] = hall.radii();
        let share = between(seed, 1, low, high);
        let radii = [a * share, b * share * between(seed, 2, 0.75, 1.0)];
        // Off the hall's middle, but well inside its floor.
        let room = (1.0 - share) * 0.5 * b;
        let angle = TAU * unit(seed, 3);
        let off = room * unit(seed, 4);
        let c = hall.centre();
        let centre = [c[0] + off * angle.cos(), c[1] + off * angle.sin()];
        let spin = TAU * unit(seed, 5);
        let mut basin = Self {
            centre,
            radii,
            turn: (spin.cos(), spin.sin()),
            lobes: Lobes::new(sub(seed, 6), 2, 5),
            level: 0.0,
            depth: (radii[1] * 0.25).clamp(3.0, 9.0),
            wall: 0.6,
            island: None,
            seed,
        };
        // The lake stands RIM below the lowest floor just outside its outline.
        // Where the hall has no floor there, the rim is its wall.
        let mut lowest = f64::INFINITY;
        let mut floors = 0;
        for k in 0..RIM_POINTS {
            let t = TAU * f64::from(k) / f64::from(RIM_POINTS);
            let (x, z) = basin.at(t, 1.2);
            if let Some((floor, _)) = hall.span(x, z) {
                lowest = lowest.min(floor);
                floors += 1;
            }
        }
        if floors < RIM_POINTS / 2 {
            return None;
        }
        basin.level = (lowest - RIM).floor().min(hall.floor() - 1.0);
        Some(basin)
    }

    /// The basin sunk deeper: a share of its width, as clear water lakes are; the host's
    /// cells of 8 blocks round off a little of a shallow bed.
    pub(in crate::caves) fn deeper(mut self) -> Self {
        self.depth = (self.radii[1] * 0.4).clamp(5.0, 12.0);
        self.wall = 1.5;
        self
    }

    /// The basin with an island rising 1–3 blocks out of the lake off its middle.
    pub(in crate::caves) fn with_island(mut self) -> Self {
        let s = sub(self.seed, 10);
        let angle = TAU * unit(s, 1);
        let (x, z) = self.at(angle, between(s, 2, 0.15, 0.45));
        let radius = (self.radii[1] * between(s, 3, 0.15, 0.3)).max(3.0);
        self.island = Some(([x, z], radius, between(s, 4, 1.0, 3.0)));
        self
    }

    /// The column at angle `t` and `rho` times the outline from its middle.
    pub(in crate::caves) fn at(&self, t: f64, rho: f64) -> (f64, f64) {
        let r = rho * (1.0 + 0.22 * self.lobes.at(t));
        let (u, v) = (r * self.radii[0] * t.cos(), r * self.radii[1] * t.sin());
        let (c, s) = self.turn;
        (
            self.centre[0] + u * c - v * s,
            self.centre[1] + u * s + v * c,
        )
    }

    /// How far out `(x, z)` lies: 1 on the outline, warped by noise.
    fn rho(&self, x: f64, z: f64) -> f64 {
        let w = 0.08 * self.radii[1];
        let dx = x - self.centre[0] + w * noise2(sub(self.seed, 7), x, z, 17.0);
        let dz = z - self.centre[1] + w * noise2(sub(self.seed, 8), x, z, 17.0);
        let (u, v) = turn(dx, dz, self.turn);
        let (u, v) = (u / self.radii[0], v / self.radii[1]);
        u.hypot(v) / (1.0 + 0.22 * self.lobes.towards(u, v))
    }

    /// Y of the basin's bed at `(x, z)` `rho` out from its middle: deepest in the middle,
    /// uneven.
    fn bed(&self, x: f64, z: f64, rho: f64) -> f64 {
        let bowl = (1.0 - rho * rho).max(0.0).sqrt();
        let rough = 1.5 * noise2(sub(self.seed, 9), x, z, 11.0);
        let bed = self.level - 1.0 - self.depth * bowl + rough;
        let Some(([ix, iz], radius, top)) = self.island else {
            return bed;
        };
        // A ragged mound: its outline warped, its top uneven.
        let warp = 0.35 * radius * noise2(sub(self.seed, 11), x, z, 9.0);
        let d = ((x - ix).hypot(z - iz) + warp) / radius;
        let mound = self.level + top + noise2(sub(self.seed, 12), x, z, 5.0);
        bed.max(mound - (self.depth + top + 2.0) * d * d)
    }

    /// A box holding its air.
    fn bounds(&self) -> Box3 {
        let reach = self.radii[0].max(self.radii[1]) * 1.35 + 0.1 * self.radii[1] + 2.0;
        Box3::around(
            self.centre,
            reach,
            self.level - self.depth - 4.0,
            self.level + 6.0,
        )
    }

    /// The depth of its air at `pos` (positive in air): from the bed up to a little above the
    /// lake, so it opens into the hall's floor.
    fn depth(&self, pos: [f64; 3]) -> f64 {
        let [x, y, z] = pos;
        let rho = self.rho(x, z);
        if rho >= 1.0 {
            return ROCK;
        }
        let edge = (1.0 - rho) * self.radii[1] * self.wall;
        (y - self.bed(x, z, rho))
            .min(self.level + 5.0 - y)
            .min(edge)
    }

    /// The lowest liquid block and the surface at `(x, z)`, inside its outline.
    pub(in crate::caves) fn pool(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        let rho = self.rho(x, z);
        if rho >= 1.0 {
            return None;
        }
        let bed = self.bed(x, z, rho).ceil();
        // An island's ground stands out of the lake.
        if self.island.is_some() && bed > self.level {
            return None;
        }
        Some((bed.min(self.level), self.level))
    }
}

/// A hall holding a lake of lava or water in a basin of its floor, water now and then fed by
/// falls from the roof.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lake {
    shape: Shape,
    basin: Basin,
    lava: bool,
    falls: Vec<Fall>,
}

impl Lake {
    /// A lake of lava in `shape`'s `basin`.
    pub(in crate::caves) fn lava(shape: Shape, basin: Basin) -> Self {
        Self {
            shape,
            basin,
            lava: true,
            falls: Vec::new(),
        }
    }

    /// A lake of water in `shape`'s `basin`, fed by `falls`.
    pub(in crate::caves) fn water(shape: Shape, basin: Basin, falls: Vec<Fall>) -> Self {
        Self {
            shape,
            basin,
            lava: false,
            falls,
        }
    }
}

impl CavernShape for Lake {
    fn bounds(&self) -> [i32; 6] {
        blocks(&self.shape.bounds().union(&self.basin.bounds()))
    }

    fn boxes(&self, out: &mut Vec<[i32; 6]>) {
        out.extend(self.shape.boxes().map(|b| blocks(&b)));
        out.push(blocks(&self.basin.bounds()));
    }

    fn carve(&self, x: f64, y: f64, z: f64) -> f32 {
        let pos = [x, y, z];
        let (air, kept) = self.shape.air_and_kept(pos, self.basin.depth(pos));
        crate::to_f32(-air.min(-kept))
    }

    fn fill(&self, x: f64, y: f64, z: f64) -> f32 {
        let pos = [x, y, z];
        crate::to_f32(self.shape.air_and_kept(pos, self.basin.depth(pos)).1)
    }

    fn span(&self, x: f64, z: f64) -> Option<(f32, f32)> {
        self.shape
            .span(x, z)
            .map(|(f, c)| (crate::to_f32(f), crate::to_f32(c)))
    }

    fn openings(&self, out: &mut Vec<Opening>) {
        out.extend_from_slice(self.shape.openings());
    }

    fn pool(&self, x: f64, z: f64) -> Option<(f32, f32)> {
        self.basin
            .pool(x, z)
            .map(|(b, l)| (crate::to_f32(b), crate::to_f32(l)))
    }

    fn lava(&self) -> bool {
        self.lava
    }

    fn falls(&self, out: &mut Vec<Fall>) {
        out.extend_from_slice(&self.falls);
    }
}

/// A whole block coordinate.
#[expect(
    clippy::cast_possible_truncation,
    reason = "block coordinates lie far inside i32"
)]
fn block(v: f64) -> i32 {
    v as i32
}

/// The blocks of `b`: `[x0, y0, z0, x1, y1, z1]`, inclusive.
fn blocks(b: &Box3) -> [i32; 6] {
    let lo = b.min.map(|v| block(v.floor()));
    let hi = b.max.map(|v| block(v.ceil()));
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}
