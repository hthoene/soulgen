//! The cave plan's caverns in the host's cave functions (`docs/design/caves.md`, section 2,
//! tools A and A'): one wrapped density per role for every kind of the plan.
//!
//! - **Entrances** (`min(input, carve)`): every cavern's air, at every depth, since both
//!   branches of Vanilla's cave formula read the entrances.
//! - **Pillars** (`max(input, fill)`): the rock a cavern keeps standing in its air (columns,
//!   bridges, ledges) and under its passages, so Vanilla's caves never cut it loose. In the
//!   passages leading to a cavern Vanilla's pillars and the provinces' fill give way: they are
//!   the walk to it. The entrances (near the ground nothing else reads the pillars) and the
//!   **noodles** (cut last) keep off that rock too.
//! - **Aquifer floodedness**: dry inside every cavern's box, so no perched pools, water walls or
//!   barriers between fluid levels fill a designed cavern (its own water comes from its
//!   package); near the sea's surface
//!   Vanilla's aquifer keeps the sea's level by itself (sea caves).
//!
//! The ravines ([`super::ravines`]) are carved the same way, before the caverns, whose rock
//! stands in them too; Vanilla's aquifer fills them as it fills Vanilla's.
//!
//! The caverns of a chunk are looked up once per thread and kept for the next batch of the
//! same chunk ([`soulgen_core::scratch::Caverns`]); a chunk without any costs one lookup.

use std::sync::Arc;

use soulgen_core::cave::CavernShape;
use soulgen_core::density::{Density, Grid, Role, Wrapped};
use soulgen_core::scratch::{ColumnOwner, with_scratch};

use super::{Caves, Ravines};

/// Density per block of a cavern's carve and fill: the terrain's slope, so the host's
/// interpolation between its cell corners puts a cavern's walls, floors and ceilings where its
/// shape has them. Steeper values would snap them to the corners: flat ceilings and stairs.
const SLOPE: f32 = 0.125;
/// The deepest carve and fill, as density: 32 blocks into the air or rock.
const DEPTH: f32 = 32.0 * SLOPE;
/// Floodedness inside a cavern's box: below every threshold of Vanilla's aquifer, a dry cell.
const DRY: f32 = -1.5;
/// How far beyond a cavern's box its aquifer cells stay dry: about one aquifer cell.
const DRY_MARGIN: i32 = 16;
/// Blocks the area of a looked-up chunk extends beyond it: batches reach a cell corner into
/// the next chunk.
const MARGIN: i32 = 8;

/// The wrapped densities of `caves`' plan and of `ravines`.
pub(crate) fn densities(
    caves: Option<&Arc<Caves>>,
    ravines: Option<&Arc<Ravines>>,
) -> Vec<Box<dyn Density>> {
    if caves.is_none() && ravines.is_none() {
        return Vec::new();
    }
    let owner = ColumnOwner::unique();
    [
        Wrapped::CaveEntrances,
        Wrapped::CavePillars,
        Wrapped::CaveNoodle,
        Wrapped::AquiferFloodedness,
    ]
    .into_iter()
    .map(|role| {
        Box::new(CaveDensity {
            caves: caves.cloned(),
            ravines: ravines.cloned(),
            role,
            owner,
        }) as Box<dyn Density>
    })
    .collect()
}

/// One wrapped role of the plan's caverns and the ravines.
#[derive(Debug)]
struct CaveDensity {
    caves: Option<Arc<Caves>>,
    ravines: Option<Arc<Ravines>>,
    role: Wrapped,
    /// Keeps the per-thread cavern buffer of this world apart from another's.
    owner: ColumnOwner,
}

/// The new value of `role` at `pos` for the host's value `v`, from the shapes reaching the
/// area.
#[inline]
fn apply(role: Wrapped, shapes: &[Arc<dyn CavernShape>], pos: [i32; 3], v: f32) -> f32 {
    let [x, y, z] = pos;
    let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
    let mut v = v;
    for shape in shapes {
        let [x0, y0, z0, x1, y1, z1] = shape.bounds();
        match role {
            Wrapped::AquiferFloodedness => {
                let m = DRY_MARGIN;
                if shape.dry()
                    && (x0 - m..=x1 + m).contains(&x)
                    && (y0 - m..=y1 + m).contains(&y)
                    && (z0 - m..=z1 + m).contains(&z)
                {
                    return v.min(DRY);
                }
            }
            _ if !((x0..=x1).contains(&x) && (y0..=y1).contains(&y) && (z0..=z1).contains(&z)) => {}
            Wrapped::CavePillars => {
                // A passage is barely wider than a pillar: one across it would close the way.
                if v > -DEPTH && shape.span(fx, fz).is_none() {
                    v = v.min((SLOPE * shape.carve(fx, fy, fz)).max(-DEPTH));
                }
                v = v.max((SLOPE * shape.fill(fx, fy, fz)).min(DEPTH));
            }
            Wrapped::CaveNoodle => v = keep(v, shape.fill(fx, fy, fz)),
            _ => {
                v = v.min((SLOPE * shape.carve(fx, fy, fz)).max(-DEPTH));
                v = keep(v, shape.fill(fx, fy, fz));
            }
        }
    }
    v
}

/// `v` closed where `fill` blocks of rock are kept; elsewhere as it is.
#[inline]
fn keep(v: f32, fill: f32) -> f32 {
    if fill > 0.0 {
        v.max((SLOPE * fill).min(DEPTH))
    } else {
        v
    }
}

impl Density for CaveDensity {
    fn role(&self) -> Role {
        Role::Wrap(self.role)
    }

    fn bounds(&self) -> (f32, f32) {
        match self.role {
            Wrapped::AquiferFloodedness => (DRY, DRY),
            _ => (-DEPTH, DEPTH),
        }
    }

    fn depends_on_y(&self) -> bool {
        true
    }

    fn sample(&self, grid: &Grid, out: &mut [f32]) {
        let last = |axis: usize| grid.coordinate(axis, grid.count[axis].saturating_sub(1));
        let (x0, z0, x1, z1) = (grid.min[0], grid.min[2], last(0), last(2));
        let chunk = [
            (x0 >> 4 << 4) - MARGIN,
            (z0 >> 4 << 4) - MARGIN,
            (x0 >> 4 << 4) + 15 + MARGIN,
            (z0 >> 4 << 4) + 15 + MARGIN,
        ];
        let area = if x1 <= chunk[2] && z1 <= chunk[3] {
            chunk
        } else {
            [x0, z0, x1, z1]
        };
        with_scratch(|scratch| {
            let caverns = scratch.caverns();
            let key = (self.owner.id(), area);
            if caverns.key != Some(key) {
                caverns.shapes.clear();
                if let Some(ravines) = &self.ravines {
                    ravines.shapes_in(area, &mut caverns.shapes);
                }
                if let Some(caves) = &self.caves {
                    caves.shapes_in(area, &mut caverns.shapes);
                }
                caverns.key = Some(key);
            }
            if caverns.shapes.is_empty() {
                return;
            }
            let shapes = &caverns.shapes;
            let mut i = 0;
            for iz in 0..grid.count[2] {
                let z = grid.coordinate(2, iz);
                for ix in 0..grid.count[0] {
                    let x = grid.coordinate(0, ix);
                    for iy in 0..grid.count[1] {
                        if let Some(o) = out.get_mut(i) {
                            *o = apply(self.role, shapes, [x, grid.coordinate(1, iy), z], *o);
                        }
                        i += 1;
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball of air of radius 10 around the origin with a column of rock of radius 2 in it.
    #[derive(Debug)]
    struct Ball;

    impl CavernShape for Ball {
        fn bounds(&self) -> [i32; 6] {
            [-12, -12, -12, 12, 12, 12]
        }

        fn carve(&self, x: f64, y: f64, z: f64) -> f32 {
            let air = 10.0 - (x * x + y * y + z * z).sqrt();
            crate::to_f32(-air.min(-f64::from(self.fill(x, y, z))))
        }

        fn fill(&self, x: f64, _: f64, z: f64) -> f32 {
            crate::to_f32(2.0 - x.hypot(z))
        }
    }

    #[test]
    fn caverns_carve_keep_their_rock_and_stay_dry() {
        let shapes: Vec<Arc<dyn CavernShape>> = vec![Arc::new(Ball)];
        let entrances = |p: [i32; 3], v| apply(Wrapped::CaveEntrances, &shapes, p, v);
        let pillars = |p: [i32; 3], v| apply(Wrapped::CavePillars, &shapes, p, v);
        let flooded = |p: [i32; 3], v| apply(Wrapped::AquiferFloodedness, &shapes, p, v);
        // Air inside the ball (at the terrain's slope), the host's value outside its box.
        assert!(entrances([6, 0, 0], 0.5) < -0.4);
        assert_eq!(entrances([0, 30, 0], 0.5), 0.5);
        // Rock of the column wins over the host's caves; beside it no pillar of rock.
        assert!(pillars([0, 3, 0], -1.0) > 0.1);
        assert!(entrances([0, 3, 0], 0.5) > 0.0);
        assert!(pillars([6, 0, 0], -1.0) < 0.0);
        // Dry in and around the box, the host's aquifer beyond.
        assert_eq!(flooded([20, 0, 0], 0.9), DRY);
        assert_eq!(flooded([40, 0, 0], 0.9), 0.9);
        // Never deeper than the bounds say.
        assert!(entrances([0, -9, 0], 0.0) >= -DEPTH);
    }
}
