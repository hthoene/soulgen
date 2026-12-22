//! The wrapped cave functions: Vanilla's noodles, spaghetti, entrances, pillars and the
//! aquifers' floodedness, changed by the provinces' character ([`crate::caves::character`]).
//! Each reads the provinces' values from the lattice points the other density functions share
//! and changes the host's value of every point in place.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role, Wrapped};
use soulgen_core::scratch::{ColumnOwner, with_scratch};

use super::{COVER, HEIGHT, LATTICE, LATTICE_SHIFT, MODULATION, bilinear, fill, lowest};
use crate::caves::character::{ENTRANCES, FILL, FLOOD, Modulation, NOODLE, ROOMS, SPAGHETTI};
use crate::caves::ground::{CLOSED, Ground};
use crate::model::Model;

/// The wrapped functions, with the bounds of what each writes in place of the host's value:
/// the host's noodles reach 64 outside their bands, the spaghetti stay within ±1 and an
/// offset, rooms and fill stay within ±1.
const WRAPPED: [(Wrapped, (f32, f32)); 5] = [
    (Wrapped::CaveNoodle, (-1.0, 66.0)),
    (Wrapped::CaveSpaghetti2d, (-1.5, 2.5)),
    (Wrapped::CaveEntrances, (-1.6, 2.5)),
    (Wrapped::CavePillars, (-1.0, 1.0)),
    (Wrapped::AquiferFloodedness, (-1.5, 1.5)),
];

/// The wrapped cave functions of `model`: none where its caves have no character or the
/// provinces have no strength.
pub(super) fn densities(model: &Arc<Model>, owner: ColumnOwner) -> Vec<Box<dyn Density>> {
    let Some(character) = model.cave_character() else {
        return Vec::new();
    };
    if !character.modulates() {
        return Vec::new();
    }
    WRAPPED
        .into_iter()
        .map(|(wrapped, bounds)| {
            Box::new(CaveDensity {
                model: Arc::clone(model),
                owner,
                wrapped,
                bounds,
            }) as Box<dyn Density>
        })
        .collect()
}

/// One wrapped cave function.
#[derive(Debug)]
struct CaveDensity {
    model: Arc<Model>,
    owner: ColumnOwner,
    wrapped: Wrapped,
    bounds: (f32, f32),
}

impl CaveDensity {
    /// Closes the host's noise caves `out` of one grid column towards the open air and, in
    /// mouths, opens its entrances wider: the ground's cover there and the lowest ground around
    /// it as `cover` and `low`.
    #[inline]
    fn cover(&self, grid: &Grid, cover: f32, low: f32, out: &mut [f32]) {
        let mouth = self.wrapped == Wrapped::CaveEntrances && cover < 0.0;
        for (i, o) in (0..grid.count[1]).zip(out.iter_mut()).rev() {
            let below = low - crate::as_f32(grid.coordinate(1, i));
            if mouth {
                *o -= Ground::widening(cover, below);
            }
            let closing = Ground::closing(cover, below);
            if closing <= 0.0 && !mouth {
                break;
            }
            *o += CLOSED * closing;
        }
    }

    /// Changes the host's values `out` of one grid column at `(x, z)` with the provinces'
    /// `modulation` there, the ground at `height`.
    #[inline]
    fn column(
        &self,
        grid: &Grid,
        [x, z]: [f64; 2],
        modulation: &Modulation,
        height: f32,
        out: &mut [f32],
    ) {
        let Some(character) = self.model.cave_character() else {
            return;
        };
        for (i, o) in (0..).zip(out.iter_mut()) {
            let y = grid.coordinate(1, i);
            let Some(fade) = character.fade(crate::as_f32(y), height) else {
                continue;
            };
            let at = [x, f64::from(y), z];
            match self.wrapped {
                Wrapped::CaveNoodle => *o += modulation[NOODLE] * fade,
                Wrapped::CaveSpaghetti2d => *o += modulation[SPAGHETTI] * fade,
                Wrapped::AquiferFloodedness => *o += modulation[FLOOD] * fade,
                Wrapped::CaveEntrances => {
                    *o += modulation[ENTRANCES] * fade;
                    if let Some(room) = character.room(at, modulation[ROOMS] * fade) {
                        *o = o.min(room);
                    }
                }
                Wrapped::CavePillars => {
                    if let Some(rock) = character.fill(at, modulation[FILL] * fade) {
                        *o = o.max(rock);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Density for CaveDensity {
    fn role(&self) -> Role {
        Role::Wrap(self.wrapped)
    }

    fn bounds(&self) -> (f32, f32) {
        self.bounds
    }

    fn depends_on_y(&self) -> bool {
        true
    }

    fn sample(&self, grid: &Grid, out: &mut [f32]) {
        let cy = grid.count[1] as usize;
        if out.len() != grid.len() || cy == 0 {
            return;
        }
        let mut columns = out.chunks_exact_mut(cy);
        let closes = matches!(
            self.wrapped,
            Wrapped::CaveNoodle | Wrapped::CaveSpaghetti2d | Wrapped::CaveEntrances
        ) && self
            .model
            .cave_character()
            .is_some_and(|c| c.ground().closes());
        let noodles = self
            .model
            .cave_character()
            .filter(|_| self.wrapped == Wrapped::CaveNoodle)
            .map(|c| c.ground().noodle_cover());
        with_scratch(|scratch| {
            let cache = scratch.lattice();
            // The lowest ground around the corners of the cell at hand.
            let mut corners = ([i32::MAX; 2], [0.0; 4]);
            for z in 0..grid.count[2] {
                let bz = grid.coordinate(2, z);
                for x in 0..grid.count[0] {
                    let bx = grid.coordinate(0, x);
                    let Some(out) = columns.next() else { continue };
                    let (i, j) = (bx >> LATTICE_SHIFT, bz >> LATTICE_SHIFT);
                    let mut point = |di: i32, dj: i32| {
                        let at = [i + di, j + dj];
                        *cache.get_or_fill(self.owner, at, |values| fill(&self.model, at, values))
                    };
                    let p = [point(0, 0), point(1, 0), point(0, 1), point(1, 1)];
                    let (dx, dz) = (bx - (i << LATTICE_SHIFT), bz - (j << LATTICE_SHIFT));
                    let at = |k: usize| bilinear(p.map(|p| p[k]), dx, dz);
                    if closes {
                        if corners.0 != [i, j] {
                            let mut low = |di: i32, dj: i32| {
                                lowest(&self.model, self.owner, cache, [i + di, j + dj])
                            };
                            corners = ([i, j], [low(0, 0), low(1, 0), low(0, 1), low(1, 1)]);
                        }
                        self.cover(
                            grid,
                            noodles.unwrap_or_else(|| at(COVER)),
                            bilinear(corners.1, dx, dz),
                            out,
                        );
                    }
                    let modulation: Modulation = std::array::from_fn(|k| at(MODULATION + k));
                    if modulation.iter().all(|m| *m == 0.0) {
                        continue;
                    }
                    debug_assert!(dx < LATTICE && dz < LATTICE);
                    self.column(
                        grid,
                        [f64::from(bx), f64::from(bz)],
                        &modulation,
                        at(HEIGHT),
                        out,
                    );
                }
            }
        });
    }
}
