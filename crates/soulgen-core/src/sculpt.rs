//! Sculpts: sparse 3D shapes in the terrain density, such as floating islands, arches and
//! overhangs (`docs/design/fantasy-nature.md`, section 2, "Sculpts").
//!
//! The ground stays a height field: the [`crate::density::Role::Surface`] density, aquifers,
//! the preliminary surface and structure heights know nothing of sculpts. A sculpt changes only
//! the 3D terrain density, and only inside the bounding boxes of its sculptures: the terrain
//! marks each lattice cell a sculpture's box reaches, and every other cell keeps the cost of
//! the height field.
//!
//! A sculpt works in blocks of depth, as the height field does: `depth` is how far a position
//! lies below the ground (positive in solid ground). A sculpture adding ground raises it to
//! its shape (`max(depth, shape)`), one carving lowers it (`min(depth, -shape)`); the terrain
//! turns depth into density and clamps it to its bounds.
//!
//! The host interpolates the terrain density between cell corners 4 blocks apart across and 8
//! high: a shape thinner than about 8–12 blocks vertically or 4–6 across vanishes or breaks up.
//! Finer details (lips, roots, drips) are blocks placed by a hook. Vanilla's slide fades all
//! terrain into air from Y 240 up, and its caves cut into solid ground more than about 12
//! blocks deep, in a sculpture as anywhere.

use std::fmt;

use crate::field::WorldModel;
use crate::role::Bounds;

/// A box of positions: `min..=max` per axis (X, Y, Z), in blocks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Aabb {
    /// Lowest X, Y and Z.
    pub min: [f32; 3],
    /// Highest X, Y and Z.
    pub max: [f32; 3],
}

impl Aabb {
    /// The rectangle of columns it covers.
    pub fn columns(&self) -> Bounds {
        Bounds {
            x0: f64::from(self.min[0]),
            z0: f64::from(self.min[2]),
            x1: f64::from(self.max[0]),
            z1: f64::from(self.max[2]),
        }
    }

    /// Whether `pos` lies inside.
    #[inline(always)]
    pub fn contains(&self, pos: [f32; 3]) -> bool {
        (0..3).all(|a| self.min[a] <= pos[a] && pos[a] <= self.max[a])
    }
}

/// Whether a sculpture adds ground or carves it away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blend {
    /// Solid inside the shape: islands, arches, overhangs.
    #[default]
    Add,
    /// Air inside the shape: the opening of an arch, a hollow below an overhang.
    Carve,
}

/// The parameters a sculpture carries for its sculpt ([`Sculpture::params`]).
pub const SCULPTURE_PARAMS: usize = 8;

/// One shape a sculpt placed: plain values, so finding sculptures allocates nothing. What the
/// parameters mean is the sculpt's own business.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sculpture {
    /// A box holding the whole shape: outside it the sculpture changes nothing.
    pub bounds: Aabb,
    /// Whether it adds or carves.
    pub blend: Blend,
    /// The shape's own randomness (jagged undersides, ...).
    pub seed: u64,
    /// Size, orientation and whatever else the shape needs.
    pub params: [f32; SCULPTURE_PARAMS],
}

/// One kind of sculpted shape (floating islands, arches, ...): where its sculptures stand and
/// what they look like. Sculptures are a pure function of the world's seed and model.
pub trait Sculpt: Send + Sync + fmt::Debug {
    /// The sculpt's name in maps and the configuration (`floating_islands`).
    fn name(&self) -> &str;

    /// Calls `found` with each of its sculptures whose bounds overlap `area`, in a fixed order.
    /// Called for every lattice cell (4 × 4 columns) the terrain computes and once per density
    /// batch that reaches a sculpture: finding none must be cheap (a test of a few cells of
    /// whatever grid places them, cached per cell where it needs the model). It runs inside
    /// the terrain's [`crate::scratch::with_scratch`]: a nested call gets a fresh scratch.
    fn sculptures(&self, area: Bounds, model: &dyn WorldModel, found: &mut dyn FnMut(Sculpture));

    /// How deep inside `sculpture` the position `pos` lies, in blocks: positive inside,
    /// negative outside, about the distance to the shape's surface near it. Called only for
    /// positions inside the sculpture's bounds, where its value should be negative, so the
    /// shape ends inside its box.
    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32;
}

/// A sculpture and the sculpt of a [`Sculpts`] that placed it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Placed {
    /// The sculpt's index.
    pub sculpt: usize,
    /// The sculpture.
    pub sculpture: Sculpture,
}

/// The sculpts of a world (none by default).
#[derive(Debug, Default)]
pub struct Sculpts {
    sculpts: Vec<Box<dyn Sculpt>>,
}

impl Sculpts {
    /// The world's sculpts, applied in this order.
    pub fn new(sculpts: Vec<Box<dyn Sculpt>>) -> Self {
        Self { sculpts }
    }

    /// Whether the world has no sculpts.
    pub fn is_empty(&self) -> bool {
        self.sculpts.is_empty()
    }

    /// The name of sculpt `index` (`None` past the last).
    pub fn name(&self, index: usize) -> Option<&str> {
        self.sculpts.get(index).map(|s| s.name())
    }

    /// Whether any sculpture's bounds overlap `area`.
    pub fn reach(&self, area: Bounds, model: &dyn WorldModel) -> bool {
        let mut any = false;
        for sculpt in &self.sculpts {
            sculpt.sculptures(area, model, &mut |_| any = true);
            if any {
                return true;
            }
        }
        false
    }

    /// Adds the sculptures whose bounds overlap `area` to `out`, sculpt by sculpt.
    pub fn collect(&self, area: Bounds, model: &dyn WorldModel, out: &mut Vec<Placed>) {
        for (index, sculpt) in self.sculpts.iter().enumerate() {
            sculpt.sculptures(area, model, &mut |sculpture| {
                out.push(Placed {
                    sculpt: index,
                    sculpture,
                });
            });
        }
    }

    /// The depth at `pos` (blocks below the ground, positive in solid ground) after the
    /// sculptures `placed`, in order, changed the height field's `depth` there.
    #[inline]
    pub fn depth(&self, placed: &[Placed], pos: [f32; 3], depth: f32) -> f32 {
        placed.iter().fold(depth, |depth, p| {
            let s = &p.sculpture;
            match self.sculpts.get(p.sculpt) {
                Some(sculpt) if s.bounds.contains(pos) => match s.blend {
                    Blend::Add => depth.max(sculpt.shape(s, pos)),
                    Blend::Carve => depth.min(-sculpt.shape(s, pos)),
                },
                _ => depth,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Ball, FlatModel};

    fn around(x: f64, z: f64, r: f64) -> Bounds {
        Bounds {
            x0: x - r,
            z0: z - r,
            x1: x + r,
            z1: z + r,
        }
    }

    #[test]
    fn adds_and_carves_inside_the_bounds_only() {
        let model = FlatModel(64);
        let sculpts = Sculpts::new(vec![Box::new(Ball(vec![
            Ball::sculpture([0.0, 100.0, 0.0], 10.0, Blend::Add),
            Ball::sculpture([0.0, 100.0, 0.0], 4.0, Blend::Carve),
            Ball::sculpture([0.0, 60.0, 40.0], 6.0, Blend::Carve),
        ]))]);
        assert_eq!(sculpts.name(0), Some("ball"));
        assert!(!sculpts.reach(around(100.0, 100.0, 2.0), &model));
        assert!(sculpts.reach(around(10.0, 0.0, 2.0), &model));
        let mut placed = Vec::new();
        sculpts.collect(around(0.0, 0.0, 2.0), &model, &mut placed);
        assert_eq!(placed.len(), 2);

        let depth = |y: f32| 64.0 - y;
        // The ball's solid shell in the air, its carved hollow, air beside it.
        assert_eq!(sculpts.depth(&placed, [0.0, 107.0, 0.0], depth(107.0)), 3.0);
        assert_eq!(
            sculpts.depth(&placed, [0.0, 101.0, 0.0], depth(101.0)),
            -3.0
        );
        assert_eq!(
            sculpts.depth(&placed, [0.0, 100.0, 12.0], depth(100.0)),
            -36.0
        );
        // The ground's height field stays below it.
        assert_eq!(sculpts.depth(&placed, [0.0, 50.0, 0.0], depth(50.0)), 14.0);
        // The third ball carves into the ground.
        placed.clear();
        sculpts.collect(around(0.0, 40.0, 1.0), &model, &mut placed);
        assert_eq!(sculpts.depth(&placed, [0.0, 60.0, 40.0], depth(60.0)), -6.0);
        assert_eq!(sculpts.depth(&placed, [0.0, 50.0, 40.0], depth(50.0)), 14.0);
    }
}
