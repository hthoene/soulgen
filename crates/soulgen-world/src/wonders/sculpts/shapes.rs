//! The shapes of the sculpted wonders as depths: positive inside, about the distance in blocks
//! to the surface nearby, negative outside (`soulgen_core::sculpt::Sculpt::shape`). Plain
//! functions of a sculpture's parameters, so a shape costs a few multiplications per position.
//!
//! Their bumps are sums of sines with phases from the sculpture's seed: smooth enough for the
//! host's 4 × 8 × 4 interpolation, irregular enough not to look turned.

use soulgen_core::sculpt::{Aabb, Blend, SCULPTURE_PARAMS, Sculpture};
use soulgen_noise::Lobes;

use super::between;

/// A floating island: a domed top over a jagged body of rock below, with a wall of rock at its
/// rim thick enough for the host's interpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lens {
    /// Centre of the rim's plane (X, Y, Z).
    pub(super) centre: [f32; 3],
    /// Radius of the rim.
    pub(super) radius: f32,
    /// Height of the dome above the rim's plane.
    pub(super) dome: f32,
    /// Depth of the cone below the rim's plane.
    pub(super) depth: f32,
    /// Phase of its bumps.
    pub(super) phase: f32,
    /// Direction of its waterfall (1 east, 2 west, 3 south, 4 north), 0 for none.
    pub(super) fall: f32,
}

/// Height of the rim's wall above and below the rim's plane.
const RIM_TOP: f32 = 3.0;
const RIM_BOTTOM: f32 = 5.0;
/// How far the outline swings in and out, a share of the radius.
const OUTLINE: f32 = 0.14;
/// The most the jagged underside reaches below the body.
const JAG: f32 = 6.5;
/// Lobes of rock hanging beside an island's main body.
const LOBES: u64 = 3;
/// The narrowest lobe, radius in blocks: narrower ones fall between the host's samples.
const LOBE_MIN: f32 = 4.0;

impl Lens {
    /// The sculpture of the island.
    pub(super) fn sculpture(&self, seed: u64) -> Sculpture {
        let [x, y, z] = self.centre;
        let r = self.radius * (1.0 + OUTLINE) + 1.0;
        Sculpture {
            bounds: Aabb {
                min: [x - r, y - self.depth - JAG - 2.0, z - r],
                max: [x + r, y + RIM_TOP + self.dome + 3.0, z + r],
            },
            blend: Blend::Add,
            seed,
            params: [
                x,
                y,
                z,
                self.radius,
                self.dome,
                self.depth,
                self.phase,
                self.fall,
            ],
        }
    }

    /// The island of `params`.
    pub(super) fn of(params: &[f32; SCULPTURE_PARAMS]) -> Self {
        let [x, y, z, radius, dome, depth, phase, fall] = *params;
        Self {
            centre: [x, y, z],
            radius,
            dome,
            depth,
            phase,
            fall,
        }
    }

    /// How far the rim lies towards `(dx, dz)` from the centre, a share of the radius: random
    /// lobes of the island's phase.
    pub(super) fn swing(&self, dx: f32, dz: f32) -> f32 {
        let lobes = Lobes::new(u64::from(self.phase.to_bits()), 2, 5);
        1.0 + OUTLINE * crate::to_f32(lobes.towards(f64::from(dx), f64::from(dz)))
    }

    /// The depth at `pos`.
    pub(super) fn depth_at(&self, pos: [f32; 3]) -> f32 {
        let [cx, cy, cz] = self.centre;
        let (dx, dy, dz) = (pos[0] - cx, pos[1] - cy, pos[2] - cz);
        let ph = self.phase;
        let hyp = dx.hypot(dz);
        let radius = self.radius * self.swing(dx, dz);
        let r = (hyp / radius).min(1.0);
        let inner = 1.0 - r;
        let bump = 1.2 * (dx * 0.21 + ph).sin() * (dz * 0.17 + ph * 1.3).cos();
        let top = RIM_TOP + self.dome * (1.0 - r * r) + bump * inner;
        let jag = inner
            * (4.0 * (dx * 0.37 + ph).sin() * (dz * 0.41 - ph).cos()
                + 2.5 * (dx * 0.9 + dz * 0.7 + ph * 2.0).sin());
        let bottom = -RIM_BOTTOM - self.underside(dx, dz) + jag;
        (top - dy).min(dy - bottom).min(radius - hyp)
    }

    /// How far the body reaches below the rim's wall at `(dx, dz)` from the centre, at most
    /// `depth - RIM_BOTTOM`: a thick shelf below the rim with a main point and smaller lobes
    /// hanging from it, the main one about below the middle.
    fn underside(&self, dx: f32, dz: f32) -> f32 {
        let seed = u64::from(self.phase.to_bits());
        let reach = (self.depth - RIM_BOTTOM).max(0.0);
        let shelf = between(seed, 1, 0.3, 0.45);
        let mut hang = 0.0_f32;
        for k in 0..=LOBES {
            let salt = k * 8;
            let (off, size, deep) = if k == 0 {
                (between(seed, 2, 0.0, 0.2), between(seed, 3, 0.45, 0.6), 1.0)
            } else {
                (
                    between(seed, salt + 2, 0.35, 0.65),
                    between(seed, salt + 3, 0.3, 0.45),
                    between(seed, salt + 4, 0.5, 0.9),
                )
            };
            let (sin, cos) = between(seed, salt + 5, 0.0, std::f32::consts::TAU).sin_cos();
            let (off, size) = (self.radius * off, (self.radius * size).max(LOBE_MIN));
            let i = 1.0 - ((dx - off * cos).hypot(dz - off * sin) / size).min(1.0);
            hang = hang.max(deep * i.powf(0.8));
        }
        let i = 1.0 - (dx.hypot(dz) / self.radius).min(1.0);
        // Grooves and ribs running down the rock.
        let ph = self.phase;
        let rough = 0.5
            + 0.3 * (dx * 0.33 + dz * 0.12 + ph).sin()
            + 0.2 * (dz * 0.29 - dx * 0.21 + ph * 1.7).sin();
        reach * (shelf * i.powf(0.4) + (1.0 - shelf) * hang) * (1.0 - 0.28 * rough * i)
    }
}

/// An arch: a band along half an ellipse standing on two legs that reach straight down into
/// the ground, thicker towards its feet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Arch {
    /// The middle between its feet at the height the legs end and the curve begins.
    pub(super) base: [f32; 3],
    /// Half the span, from the middle to the axis of a leg.
    pub(super) half_span: f32,
    /// Height of the curve's axis above the base.
    pub(super) rise: f32,
    /// Direction from one foot to the other, radians.
    pub(super) angle: f32,
    /// Half the thickness of the band at its top.
    pub(super) thickness: f32,
    /// Half the width of the band across, at its top.
    pub(super) width: f32,
}

/// How much thicker the feet are than the top, a share.
const FEET: f32 = 0.7;
/// How far below the base the legs go.
const LEGS: f32 = 12.0;

impl Arch {
    /// The sculpture of the arch.
    pub(super) fn sculpture(&self, seed: u64) -> Sculpture {
        let [x, y, z] = self.base;
        let thick = self.thickness.max(self.width) * (1.0 + FEET) + 2.0;
        let r = self.half_span + thick;
        Sculpture {
            bounds: Aabb {
                min: [x - r, y - LEGS, z - r],
                max: [x + r, y + self.rise + self.thickness + 3.0, z + r],
            },
            blend: Blend::Add,
            seed,
            params: [
                x,
                y,
                z,
                self.half_span,
                self.rise,
                self.angle,
                self.thickness,
                self.width,
            ],
        }
    }

    /// The arch of `params`.
    pub(super) fn of(params: &[f32; SCULPTURE_PARAMS]) -> Self {
        let [x, y, z, half_span, rise, angle, thickness, width] = *params;
        Self {
            base: [x, y, z],
            half_span,
            rise,
            angle,
            thickness,
            width,
        }
    }

    /// The depth at `pos`; `phase` varies its surface.
    pub(super) fn depth_at(&self, pos: [f32; 3], phase: f32) -> f32 {
        let [bx, by, bz] = self.base;
        let (dx, dy, dz) = (pos[0] - bx, pos[1] - by, pos[2] - bz);
        let (sin, cos) = self.angle.sin_cos();
        let along = dx * cos + dz * sin;
        let across = -dx * sin + dz * cos;
        let (a, b) = (self.half_span.max(1.0), self.rise.max(1.0));
        // Distance to the curve's axis: the ellipse above the base, the legs' lines below.
        let off = if dy > 0.0 {
            let (u, v) = (along / a, dy / b);
            let e = u.hypot(v);
            let grad = (along / (a * a)).hypot(dy / (b * b)) / e.max(1e-3);
            (e - 1.0) / grad.max(1e-3)
        } else {
            along.abs() - a
        };
        let feet = (along.abs() / a).min(1.2).powi(4);
        let thick = self.thickness * (1.0 + FEET * feet);
        let wide = self.width * (1.0 + FEET * feet);
        let bump = 1.2 * (along * 0.3 + phase).sin() * (dy * 0.25 + across * 0.2).cos();
        let e = (off / thick).hypot(across / wide);
        (1.0 - e) * thick.min(wide) + bump
    }
}

/// A sea stack: a column of rock narrowing upwards with a rounded top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pillar {
    /// Centre of its foot (below the sea floor).
    pub(super) foot: [f32; 3],
    /// Radius at its foot.
    pub(super) radius: f32,
    /// Y of its top.
    pub(super) top: f32,
    /// Phase of its bumps.
    pub(super) phase: f32,
}

impl Pillar {
    /// The sculpture of the pillar.
    pub(super) fn sculpture(&self, seed: u64) -> Sculpture {
        let [x, y, z] = self.foot;
        let r = self.radius * 1.15 + 2.0;
        Sculpture {
            bounds: Aabb {
                min: [x - r, y, z - r],
                max: [x + r, self.top + 3.0, z + r],
            },
            blend: Blend::Add,
            seed,
            params: [x, y, z, self.radius, self.top, self.phase, 0.0, 0.0],
        }
    }

    /// The pillar of `params`.
    pub(super) fn of(params: &[f32; SCULPTURE_PARAMS]) -> Self {
        let [x, y, z, radius, top, phase, ..] = *params;
        Self {
            foot: [x, y, z],
            radius,
            top,
            phase,
        }
    }

    /// The depth at `pos`.
    pub(super) fn depth_at(&self, pos: [f32; 3]) -> f32 {
        let [fx, fy, fz] = self.foot;
        let (dx, dz) = (pos[0] - fx, pos[2] - fz);
        let rise = (pos[1] - fy) / (self.top - fy).max(1.0);
        let ph = self.phase;
        let hyp = dx.hypot(dz);
        // Random lobes, turning slowly with height.
        let lobes = Lobes::new(u64::from(ph.to_bits()), 2, 4);
        let angle = f64::from(dz.atan2(dx) + pos[1] * 0.05);
        let swing = 1.0 + 0.13 * crate::to_f32(lobes.at(angle));
        let radius = self.radius * (1.0 - 0.3 * rise.clamp(0.0, 1.0)) * swing;
        let dome = 1.5 * (1.0 - (hyp / radius.max(1.0)).powi(2));
        (radius - hyp).min(self.top + dome - pos[1])
    }
}

/// A rock shelf: a flattened ellipsoid sticking out of a cliff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Shelf {
    /// Its centre.
    pub(super) centre: [f32; 3],
    /// Half its length along `angle`, half its width across, half its thickness.
    pub(super) half: [f32; 3],
    /// The direction it sticks out to, radians.
    pub(super) angle: f32,
}

impl Shelf {
    /// The sculpture of the shelf.
    pub(super) fn sculpture(&self, seed: u64) -> Sculpture {
        let [x, y, z] = self.centre;
        let r = self.half[0].max(self.half[1]) + 2.0;
        Sculpture {
            bounds: Aabb {
                min: [x - r, y - self.half[2] - 2.0, z - r],
                max: [x + r, y + self.half[2] + 2.0, z + r],
            },
            blend: Blend::Add,
            seed,
            params: [
                x,
                y,
                z,
                self.half[0],
                self.half[1],
                self.half[2],
                self.angle,
                0.0,
            ],
        }
    }

    /// The shelf of `params`.
    pub(super) fn of(params: &[f32; SCULPTURE_PARAMS]) -> Self {
        let [x, y, z, length, width, thickness, angle, _] = *params;
        Self {
            centre: [x, y, z],
            half: [length, width, thickness],
            angle,
        }
    }

    /// The depth at `pos`; `phase` varies its underside.
    pub(super) fn depth_at(&self, pos: [f32; 3], phase: f32) -> f32 {
        let [cx, cy, cz] = self.centre;
        let (dx, dy, dz) = (pos[0] - cx, pos[1] - cy, pos[2] - cz);
        let (sin, cos) = self.angle.sin_cos();
        let along = dx * cos + dz * sin;
        let across = -dx * sin + dz * cos;
        let [a, b, c] = self.half.map(|h| h.max(1.0));
        let bump = 1.0 * (along * 0.4 + phase).sin() * (across * 0.35 - phase).cos();
        let e = (along / a).hypot(across / b).hypot(dy / c);
        (1.0 - e) * c + bump
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sculpture, a position inside it and its shape.
    type Case<'a> = (Sculpture, [f32; 3], &'a dyn Fn([f32; 3]) -> f32);

    #[test]
    fn shapes_are_solid_inside_and_end_inside_their_bounds() {
        let lens = Lens {
            centre: [0.0, 150.0, 0.0],
            radius: 14.0,
            dome: 4.0,
            depth: 18.0,
            phase: 0.3,
            fall: 0.0,
        };
        let arch = Arch {
            base: [0.0, 80.0, 0.0],
            half_span: 30.0,
            rise: 26.0,
            angle: 0.4,
            thickness: 6.0,
            width: 8.0,
        };
        let pillar = Pillar {
            foot: [0.0, 40.0, 0.0],
            radius: 6.0,
            top: 95.0,
            phase: 1.0,
        };
        let shelf = Shelf {
            centre: [0.0, 100.0, 0.0],
            half: [8.0, 6.0, 5.0],
            angle: 1.0,
        };
        let (sin, cos) = 0.4_f32.sin_cos();
        let cases: [Case<'_>; 4] = [
            (lens.sculpture(1), [0.0, 148.0, 0.0], &|p| lens.depth_at(p)),
            (arch.sculpture(2), [0.0, 106.0, 0.0], &|p| {
                arch.depth_at(p, 0.5)
            }),
            (pillar.sculpture(3), [0.0, 70.0, 0.0], &|p| {
                pillar.depth_at(p)
            }),
            (shelf.sculpture(4), [0.0, 100.0, 0.0], &|p| {
                shelf.depth_at(p, 0.2)
            }),
        ];
        for (sculpture, inside, depth) in cases {
            assert!(depth(inside) > 3.0, "{sculpture:?} at {inside:?}");
            let Aabb { min, max } = sculpture.bounds;
            for (x, z) in [(min[0], 0.0), (max[0], 0.0), (0.0, min[2]), (0.0, max[2])] {
                assert!(depth([x, inside[1], z]) < 0.0, "{sculpture:?} at {x}, {z}");
            }
            assert!(depth([0.0, max[1], 0.0]) < 0.0, "{sculpture:?} on top");
        }
        // The arch is open below its top and stands on its legs.
        assert!(arch.depth_at([0.0, 85.0, 0.0], 0.5) < 0.0);
        assert!(arch.depth_at([30.0 * cos, 75.0, 30.0 * sin], 0.5) > 3.0);
        // The island floats.
        assert!(lens.depth_at([0.0, 120.0, 0.0]) < 0.0);
    }
}
