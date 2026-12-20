//! Underground sites (`docs/design/caves.md`, section 2, "The cave plan", 3, and section 6,
//! "Structures"): where Vanilla's underground structures may stand, so caverns keep clear of
//! them.
//!
//! Computed from the host's placement as [`crate::sites`] does for surface structures, and
//! conservatively: every candidate chunk counts, whether the structure then starts there or
//! not. Trial chambers and ancient cities follow their sets' `random_spread` placement; ancient
//! cities start only in the deep dark, which lies where the erosion is low, so their candidates
//! elsewhere are left out. Strongholds lie on concentric rings; their positions are predicted
//! from the ring placement before its biome search, which moves each by up to 112 blocks.

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::seed::WorldSeed;

use crate::sites::{JavaRandom, Spread};

/// `minecraft:trial_chambers`: spacing 34, separation 12.
const TRIAL_CHAMBERS: Spread = Spread {
    spacing: 34,
    limit: 22,
    salt: 94_251_327,
    triangular: false,
};
/// `minecraft:ancient_cities`: spacing 24, separation 8.
const ANCIENT_CITIES: Spread = Spread {
    spacing: 24,
    limit: 16,
    salt: 20_083_232,
    triangular: false,
};
/// How far a trial chamber or ancient city reaches from its start chunk: its jigsaw's
/// `max_distance_from_center`.
const JIGSAW_REACH: i32 = 116;
/// Block Y a trial chamber spans: its start lies at −40 to −20 (data pack heights) and its
/// corridors and rooms reach about 20 blocks below and 30 above.
const TRIAL_CHAMBER_Y: (i32, i32) = (-60, 10);
/// Block Y an ancient city spans: its start lies at −27 (data pack height).
const ANCIENT_CITY_Y: (i32, i32) = (-64, 0);
/// Erosion from which the deep dark, and with it every ancient city, never lies (Vanilla's
/// deep dark spans erosion up to −0.375; a margin keeps the prediction conservative).
const DEEP_DARK_EROSION: f32 = -0.275;
/// `minecraft:strongholds`: distance, spread and count of its concentric rings.
const RINGS: (i32, i32, i32) = (32, 3, 128);
/// How far a stronghold reaches from its predicted chunk: the ring search's 112 blocks and
/// the spread of its pieces.
const STRONGHOLD_REACH: i32 = 112 + 128;

/// The candidates of the underground structures of a world.
#[derive(Debug)]
pub(super) struct Underground {
    seed: i64,
    /// Predicted stronghold chunks.
    strongholds: Vec<(i32, i32)>,
    /// The highest block of a stronghold: below the sea level.
    stronghold_top: i32,
}

impl Underground {
    pub(super) fn new(seed: WorldSeed, sea_level: i32) -> Self {
        Self {
            seed: seed.value(),
            strongholds: rings(seed.value()),
            stronghold_top: sea_level,
        }
    }

    /// Whether the box `[x0, y0, z0, x1, y1, z1]` (inclusive) keeps `clearance` blocks from
    /// every underground structure that may stand there.
    pub(super) fn clear(&self, model: &dyn WorldModel, bounds: [i32; 6], clearance: i32) -> bool {
        let [x0, y0, z0, x1, y1, z1] = bounds;
        let grown = [
            x0 - clearance,
            y0 - clearance,
            z0 - clearance,
            x1 + clearance,
            y1 + clearance,
            z1 + clearance,
        ];
        let near = |cx: i32, cz: i32, reach: i32| {
            let (bx, bz) = (cx * 16 + 8, cz * 16 + 8);
            bx + reach >= grown[0]
                && bx - reach <= grown[3]
                && bz + reach >= grown[2]
                && bz - reach <= grown[5]
        };
        let spans = |(low, high): (i32, i32)| high >= grown[1] && low <= grown[4];
        if spans((i32::MIN, self.stronghold_top))
            && self
                .strongholds
                .iter()
                .any(|&(cx, cz)| near(cx, cz, STRONGHOLD_REACH))
        {
            return false;
        }
        let mut hit = false;
        if spans(TRIAL_CHAMBER_Y) {
            self.each(TRIAL_CHAMBERS, grown, |cx, cz| {
                hit |= near(cx, cz, JIGSAW_REACH);
            });
        }
        if !hit && spans(ANCIENT_CITY_Y) {
            self.each(ANCIENT_CITIES, grown, |cx, cz| {
                if !hit && near(cx, cz, JIGSAW_REACH) {
                    hit = deep_dark(model, cx, cz);
                }
            });
        }
        !hit
    }

    /// Calls `f` with the candidate chunk of every region of `spread` that may reach the
    /// blocks of `grown`.
    fn each(&self, spread: Spread, grown: [i32; 6], mut f: impl FnMut(i32, i32)) {
        let region = |b: i32, by: i32| (b + by).div_euclid(16).div_euclid(spread.spacing);
        let reach = JIGSAW_REACH + 16;
        for rz in region(grown[2], -reach)..=region(grown[5], reach) {
            for rx in region(grown[0], -reach)..=region(grown[3], reach) {
                let (cx, cz) = spread.candidate(self.seed, rx, rz);
                f(cx, cz);
            }
        }
    }
}

/// Whether the deep dark may lie under chunk `(cx, cz)`.
fn deep_dark(model: &dyn WorldModel, cx: i32, cz: i32) -> bool {
    let mut sample = [ColumnSample::default()];
    model.sample(
        &[[cx * 16 + 8, cz * 16 + 8]],
        FieldSet::of(&[Field::Erosion]),
        &mut sample,
    );
    sample[0].climate.erosion < DEEP_DARK_EROSION
}

/// The strongholds' chunks before the ring placement's biome search
/// (`ChunkGeneratorStructureState.generateRingPositions`).
fn rings(seed: i64) -> Vec<(i32, i32)> {
    let (distance, mut spread, count) = RINGS;
    let mut random = JavaRandom::new(seed);
    let mut angle = random.next_double() * std::f64::consts::TAU;
    let (mut in_circle, mut circle) = (0, 0);
    let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for i in 0..count {
        let d = f64::from(4 * distance + distance * circle * 6)
            + (random.next_double() - 0.5) * f64::from(distance) * 2.5;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "ring positions are a few thousand chunks"
        )]
        out.push((
            (angle.cos() * d).round() as i32,
            (angle.sin() * d).round() as i32,
        ));
        // The biome search's own random is forked off.
        random.next_long();
        angle += std::f64::consts::TAU / f64::from(spread);
        in_circle += 1;
        if in_circle == spread {
            circle += 1;
            in_circle = 0;
            spread += 2 * spread / (circle + 1);
            spread = spread.min(count - i);
            angle += random.next_double() * std::f64::consts::TAU;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first ring holds three strongholds about 1 280 to 2 800 blocks from 0, 0, a third
    /// of a turn apart.
    #[test]
    fn first_ring_lies_where_vanilla_puts_it() {
        let rings = rings(0);
        assert_eq!(rings.len(), 128);
        for &(cx, cz) in &rings[..3] {
            let d = f64::from(cx).hypot(f64::from(cz)) * 16.0;
            assert!((1200.0..=2800.0).contains(&d), "{d}");
        }
        let angle = |(cx, cz): (i32, i32)| f64::from(cz).atan2(f64::from(cx));
        let step = (angle(rings[1]) - angle(rings[0])).rem_euclid(std::f64::consts::TAU);
        assert!((step - std::f64::consts::TAU / 3.0).abs() < 0.05, "{step}");
    }
}
