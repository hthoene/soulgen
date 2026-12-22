//! The wrapped cave functions: Vanilla's noodles, spaghetti, entrances, pillars and the
//! aquifers' floodedness, changed by the provinces' character ([`crate::caves::character`]).
//! Each reads the provinces' values from the lattice points the other density functions share
//! and changes the host's value of every point in place.

use std::sync::Arc;

use soulgen_core::density::{Density, Grid, Role, Wrapped};
use soulgen_core::scratch::{ColumnOwner, LatticeCache, with_scratch};

use super::{COVER, HEIGHT, LATTICE, LATTICE_SHIFT, MODULATION, bilinear, fill, lowest};
use crate::caves::character::{
    CaveCharacter, ENTRANCES, FILL, FLOOD, Modulation, NOODLE, ROOMS, SPAGHETTI,
};
use crate::caves::ground::Ground;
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

/// How far around a lattice point thicker cover counts, in lattice points.
const SLANT_REACH: i32 = 4;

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
    /// Closes the host's noise caves `out` of one grid column at block `(x, z)` towards the open air and, in
    /// mouths, opens its entrances wider: the ground's cover there and the lowest ground around
    /// it as `cover` and `low`.
    #[inline]
    fn cover(&self, grid: &Grid, [x, z]: [i32; 2], cover: f32, low: f32, out: &mut [f32]) {
        let ground = self
            .model
            .cave_character()
            .filter(|_| self.wrapped != Wrapped::CaveNoodle)
            .map(CaveCharacter::ground);
        let mouth = self.wrapped == Wrapped::CaveEntrances && cover < 0.0;
        for (i, o) in (0..grid.count[1]).zip(out.iter_mut()).rev() {
            let y = grid.coordinate(1, i);
            let below = low - crate::as_f32(y);
            if mouth {
                *o -= Ground::widening(cover, below);
            }
            let closed = ground.map_or_else(
                || Ground::closed(cover, below),
                |g| g.bent([x, y, z], cover, below),
            );
            if closed < self.bounds.0 && !mouth {
                break;
            }
            *o = o.max(closed);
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
                Wrapped::CaveSpaghetti2d => {
                    *o += character.uneven(at, modulation[SPAGHETTI]) * fade;
                }
                Wrapped::AquiferFloodedness => *o += modulation[FLOOD] * fade,
                Wrapped::CaveEntrances => {
                    *o += character.uneven(at, modulation[ENTRANCES]) * fade;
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

/// The cover of closed rock at lattice point `at`, slanting down from the thicker cover around
/// it: where it ends at once (land by a river or lake, a mouth's outline) the caves below end
/// in a slope, not in an upright wall.
fn slanted(model: &Model, owner: ColumnOwner, cache: &mut LatticeCache, at: [i32; 2]) -> f32 {
    let Some(character) = model.cave_character() else {
        return 0.0;
    };
    let slant = character.ground().slant(at.map(|v| v << LATTICE_SHIFT));
    let mut cover = f32::NEG_INFINITY;
    for dj in -SLANT_REACH..=SLANT_REACH {
        for di in -SLANT_REACH..=SLANT_REACH {
            let p = [at[0] + di, at[1] + dj];
            let v = cache.get_or_fill(owner, p, |values| fill(model, p, values));
            let away = crate::as_f32(LATTICE) * crate::as_f32(di).hypot(crate::as_f32(dj));
            cover = cover.max(v[COVER] - slant * away);
        }
    }
    cover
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
            // The lowest ground and the cover around the corners of the cell at hand.
            let mut corners = ([i32::MAX; 2], [(0.0, 0.0); 4]);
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
                            let mut rim = |di: i32, dj: i32| {
                                let at = [i + di, j + dj];
                                let low = lowest(&self.model, self.owner, cache, at);
                                let cover = noodles
                                    .unwrap_or_else(|| slanted(&self.model, self.owner, cache, at));
                                (low, cover)
                            };
                            corners = ([i, j], [rim(0, 0), rim(1, 0), rim(0, 1), rim(1, 1)]);
                        }
                        self.cover(
                            grid,
                            [bx, bz],
                            bilinear(corners.1.map(|c| c.1), dx, dz),
                            bilinear(corners.1.map(|c| c.0), dx, dz),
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

#[cfg(test)]
mod tests {
    use soulgen_core::seed::WorldSeed;

    use super::*;
    use crate::caves::character::FILL_MOST;
    use crate::caves::ground::CLOSED_MOST;

    /// The rock that closes the host's shallow caves is about as shallow as they are, and the
    /// cover comes and goes in slopes: denser rock or a step would leave plane walls on the
    /// host's cells.
    #[test]
    fn closed_caves_leave_no_plane_walls() {
        let config = crate::config::schema()
            .resolve(soulgen_config::DEFAULT_PRESET, None)
            .unwrap();
        let model = Arc::new(Model::new(&config, WorldSeed::new(7)).unwrap());
        let owner = ColumnOwner::unique();
        let grid = Grid {
            min: [-400, -64, 800],
            step: [4, 8, 4],
            count: [64, 40, 64],
        };
        let sampled = |wrapped, input| {
            let all = densities(&model, owner);
            let density = all.iter().find(|d| d.role() == Role::Wrap(wrapped));
            let mut out = vec![input; grid.len()];
            density.unwrap().sample(&grid, &mut out);
            out
        };
        let most = |out: &[f32]| out.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let spaghetti = most(&sampled(Wrapped::CaveSpaghetti2d, -0.05));
        assert!(
            spaghetti > 0.0 && spaghetti < 2.0 * CLOSED_MOST,
            "{spaghetti}"
        );
        let pillars = most(&sampled(Wrapped::CavePillars, -1.0));
        assert!(pillars > 0.0 && pillars <= FILL_MOST, "{pillars}");
        // Slanting by about 2 blocks per block at most, and up to half as much again as the slope
        // itself changes along the edge.
        with_scratch(|scratch| {
            let mut cover = |i, j| slanted(&model, owner, scratch.lattice(), [i, j]);
            let steepest = (0..4096)
                .map(|k| (k % 64 - 100, k / 64 + 200))
                .map(|(i, j)| (cover(i + 1, j) - cover(i, j)).abs())
                .fold(0.0, f32::max);
            assert!(steepest <= 18.0, "{steepest} blocks over {LATTICE}");
        });
    }
}
