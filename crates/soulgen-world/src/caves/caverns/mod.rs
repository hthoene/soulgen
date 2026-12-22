//! The shapes of the great caverns (`docs/design/caves.md`, C1–C8): great halls with columns,
//! bridges and terraces, chasms with ledges and bridges, shafts and light shafts, karst
//! galleries, walk-in mouths and passages, sinkholes and sea caves.
//!
//! Every shape is a plain value built once per cavern and a pure function of position: its
//! depth at a point is positive in the cavern's air, about the distance in blocks to its rock
//! nearby, and negative in rock. Rock the shape keeps standing inside its air (columns, bridges,
//! ledges) is part of the shape: there the depth is negative too. The host samples shapes on
//! its cells of 4 × 8 × 4 blocks, so nothing here is thinner than about 8 blocks vertically or
//! 4 across. Outlines are warped by noise and lobes, never round, straight or evenly spaced.

mod abyss;
mod build;
mod chasm;
mod funnel;
mod galleries;
mod hall;
mod kinds;
mod passage;
mod shaft;

#[cfg(test)]
mod tests;

pub(crate) use abyss::Abyss;
pub(crate) use build::{
    Great, HallSpec, Site, approach_on, build, build_abyss, build_hall, build_spec, ground,
    river_at, shape,
};
pub(crate) use chasm::Chasm;
pub(crate) use funnel::Funnel;
pub(crate) use galleries::Galleries;
pub(crate) use hall::{Hall, HallVariant};
pub(in crate::caves) use kinds::{
    CHASMS, GREAT_HALLS, KARST_GALLERIES, MOUNTAIN_HALLS, SEA_CAVES, SHAFTS, SINKHOLES,
    WALK_IN_MOUTHS,
};
pub(crate) use passage::Passage;
pub(crate) use shaft::Shaft;

use soulgen_core::cave::Opening;
use soulgen_noise::hash::{self, mix64};
use soulgen_noise::{gradient2, gradient3};

/// The depth far outside every part: rock.
pub(crate) const ROCK: f64 = -1.0e3;

/// A box of positions `min..=max` per axis (X, Y, Z), in blocks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Box3 {
    /// Lowest X, Y and Z.
    pub(crate) min: [f64; 3],
    /// Highest X, Y and Z.
    pub(crate) max: [f64; 3],
}

impl Box3 {
    /// The box around `centre` reaching `reach` blocks across and from `y0` to `y1`.
    pub(crate) fn around(centre: [f64; 2], reach: f64, y0: f64, y1: f64) -> Self {
        Self {
            min: [centre[0] - reach, y0, centre[1] - reach],
            max: [centre[0] + reach, y1, centre[1] + reach],
        }
    }

    /// Whether `pos` lies inside.
    #[inline]
    pub(crate) fn contains(&self, pos: [f64; 3]) -> bool {
        (0..3).all(|a| self.min[a] <= pos[a] && pos[a] <= self.max[a])
    }

    /// The smallest box holding both.
    pub(crate) fn union(&self, other: &Self) -> Self {
        Self {
            min: [0, 1, 2].map(|a| self.min[a].min(other.min[a])),
            max: [0, 1, 2].map(|a| self.max[a].max(other.max[a])),
        }
    }
}

/// One part of a cavern.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Part {
    /// A great hall.
    Hall(Hall),
    /// A chasm.
    Chasm(Chasm),
    /// A shaft or light shaft.
    Shaft(Shaft),
    /// A passage: a mouth, an approach, a window, a sea cave.
    Passage(Passage),
    /// A sinkhole's funnel.
    Funnel(Funnel),
    /// Stacked karst galleries.
    Galleries(Galleries),
    /// The abyss's shaft.
    Abyss(Abyss),
}

impl Part {
    /// A box holding the part's air.
    pub(crate) fn bounds(&self) -> Box3 {
        match self {
            Self::Hall(p) => p.bounds(),
            Self::Chasm(p) => p.bounds(),
            Self::Shaft(p) => p.bounds(),
            Self::Passage(p) => p.bounds(),
            Self::Funnel(p) => p.bounds(),
            Self::Galleries(p) => p.bounds(),
            Self::Abyss(p) => p.bounds(),
        }
    }

    /// The depth at `pos` (positive in air), for positions inside [`Self::bounds`].
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        match self {
            Self::Hall(p) => p.depth(pos),
            Self::Chasm(p) => p.depth(pos),
            Self::Shaft(p) => p.depth(pos),
            Self::Passage(p) => p.depth(pos),
            Self::Funnel(p) => p.depth(pos),
            Self::Galleries(p) => p.depth(pos),
            Self::Abyss(p) => p.depth(pos),
        }
    }

    /// How deep `pos` lies inside rock the part keeps standing in its air (columns, bridges,
    /// ledges): positive inside, negative elsewhere. Vanilla's caves must not cut it.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        match self {
            Self::Hall(p) => p.kept(pos),
            Self::Chasm(p) => p.kept(pos),
            Self::Shaft(p) => p.kept(pos),
            Self::Abyss(p) => p.kept(pos),
            _ => ROCK,
        }
    }

    /// The floor and ceiling of the part's main space at column `(x, z)`, if it has one there.
    pub(crate) fn span(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        match self {
            Self::Hall(p) => p.span(x, z),
            Self::Chasm(p) => p.span(x, z),
            _ => None,
        }
    }
}

/// A cavern's shape: its parts, joined by their air.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Shape {
    parts: Vec<(Box3, Part)>,
    bounds: Box3,
    openings: Vec<Opening>,
}

impl Shape {
    /// The shape of `parts`, opening to the sky at `openings`.
    pub(crate) fn new(parts: Vec<Part>, openings: Vec<Opening>) -> Self {
        let mut bounds: Option<Box3> = None;
        let parts: Vec<(Box3, Part)> = parts
            .into_iter()
            .map(|p| {
                let b = p.bounds();
                bounds = Some(bounds.map_or(b, |a| a.union(&b)));
                (b, p)
            })
            .collect();
        Self {
            parts,
            bounds: bounds.unwrap_or_default(),
            openings,
        }
    }

    /// Where it opens to the sky.
    pub(crate) fn openings(&self) -> &[Opening] {
        &self.openings
    }

    /// A box holding all its air.
    pub(crate) fn bounds(&self) -> Box3 {
        self.bounds
    }

    /// Boxes holding its air part by part, passages stretch by stretch.
    pub(crate) fn boxes(&self) -> impl Iterator<Item = Box3> + '_ {
        self.parts.iter().flat_map(|(b, p)| {
            let pieces: Box<dyn Iterator<Item = Box3>> = match p {
                Part::Passage(p) => Box::new(p.pieces()),
                _ => Box::new(std::iter::once(*b)),
            };
            pieces
        })
    }

    /// Its parts.
    pub(crate) fn parts(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().map(|(_, p)| p)
    }

    /// The depth at `pos`: the deepest of its parts' (positive in air), [`ROCK`] outside all.
    /// Rock a part keeps standing stays rock where another part's air reaches it.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let (air, kept) = self.air_and_kept(pos, ROCK);
        air.min(-kept)
    }

    /// How deep `pos` lies inside rock a part keeps standing: the deepest, [`ROCK`] outside all.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        self.air_and_kept(pos, ROCK).1
    }

    /// The deepest air of its parts at `pos` and the deepest rock they keep. The bed under a
    /// passage reaches into the halls it leads to, as a ramp or bridge, but ends where any
    /// other part's air begins, or `beside` it (the depth in a river or lake of the cavern): it
    /// never bars another passage, a shaft or water.
    pub(crate) fn air_and_kept(&self, pos: [f64; 3], beside: f64) -> (f64, f64) {
        if !self.bounds.contains(pos) {
            return (beside, ROCK);
        }
        let (mut halls, mut open) = (ROCK, beside);
        let (mut kept, mut bed) = (ROCK, ROCK);
        for (_, p) in self.parts.iter().filter(|(b, _)| b.contains(pos)) {
            let air = p.depth(pos);
            match p {
                Part::Hall(_) => halls = halls.max(air),
                Part::Passage(p) => {
                    open = open.max(air);
                    bed = bed.max(p.bed(pos));
                }
                _ => open = open.max(air),
            }
            kept = kept.max(p.kept(pos));
        }
        (halls.max(open), kept.max(bed.min(-open)))
    }

    /// The floor and ceiling of its main space at column `(x, z)`: the highest-reaching part's.
    pub(crate) fn span(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        self.parts()
            .filter_map(|p| p.span(x, z))
            .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
    }
}

/// A random number in `0..1` from `seed` and `salt`.
pub(crate) fn unit(seed: u64, salt: u64) -> f64 {
    hash::unit(mix64(seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15)))
}

/// A random number in `low..high` from `seed` and `salt`.
pub(crate) fn between(seed: u64, salt: u64, low: f64, high: f64) -> f64 {
    low + (high - low) * unit(seed, salt)
}

/// A seed of its own for `salt`, from `seed`.
pub(crate) fn sub(seed: u64, salt: u64) -> u64 {
    mix64(seed ^ salt.wrapping_mul(0xd1b5_4a32_d192_ed03))
}

/// Smooth 2D noise in `-1..=1` with features about `scale` blocks apart.
#[inline]
pub(crate) fn noise2(seed: u64, x: f64, z: f64, scale: f64) -> f64 {
    gradient2(seed, x / scale, z / scale)
}

/// Smooth 3D noise in about `-1..=1` with features about `scale` blocks apart.
#[inline]
pub(crate) fn noise3(seed: u64, pos: [f64; 3], scale: f64) -> f64 {
    gradient3(seed, pos[0] / scale, pos[1] / scale, pos[2] / scale)
}

/// Smooth 1D noise in `-1..=1` along `t` with features about `scale` apart.
#[inline]
pub(crate) fn noise1(seed: u64, t: f64, scale: f64) -> f64 {
    gradient2(seed, t / scale, 0.37)
}

/// `(x, z)` turned by the angle whose cosine and sine are `(c, s)`.
#[inline]
pub(crate) fn turn(x: f64, z: f64, (c, s): (f64, f64)) -> (f64, f64) {
    (x * c + z * s, z * c - x * s)
}

/// `0` at `edge0`, `1` at `edge1`, smooth between.
#[inline]
pub(crate) fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A small count as a coordinate factor.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of parts and columns, far below 2^52"
)]
pub(crate) fn count(v: usize) -> f64 {
    v as f64
}

/// The whole part of a small non-negative draw.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "draws of a few dozen at most, clamped to be non-negative"
)]
pub(crate) fn whole(v: f64) -> usize {
    v.max(0.0) as usize
}
