//! Siting of the legendary tier (`docs/design/caves.md`, section 3.5): nearly every legendary
//! cell holds one cavern, at a random spot on dry land.

use soulgen_core::cave::Character;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::wonder_grid::Candidate;
use soulgen_noise::hash::{self, mix64};

use super::{CLIMATE, CavePlan, PICK, Sited, TRIES, TierSet, pick};

/// The nearest two legendary caverns of a kind lie: never side by side.
const LEGENDARY_APART: f64 = 4096.0;
/// The fields telling whether a spot lies on dry land.
const GROUND: FieldSet = FieldSet::of(&[Field::Height, Field::WaterLevel]);
const FALLBACK: u64 = 0xfa11;
const GATE: u64 = 0x6a7e;

impl CavePlan {
    /// The legendary cavern of candidate `c`: nearly every cell holds one. Its spots on dry land
    /// (a legendary cavern is reached on foot) first try a few kinds drawn by how well they fit
    /// there; where none finds room, every other kind its province allows tries in a fresh draw.
    /// A kind takes part only by its own chance (fit and frequency, one draw per cell): kinds
    /// that fit well at their tuned frequency always do, ill-fitting ones seldom fill a cell,
    /// and a kind's frequency counts even where it is the only one with room.
    /// None of `own`, and none within [`LEGENDARY_APART`] of a neighbour's cavern of its kind.
    pub(super) fn site_legendary(
        &self,
        model: &dyn WorldModel,
        tier: &TierSet,
        c: &Candidate,
        own: &[u16],
    ) -> Option<Sited> {
        let near = self.neighbour_sites(model, tier, c.cell);
        let gates: Vec<f64> = (0..tier.members.len() as u64)
            .map(|i| hash::unit(mix64(c.seed ^ GATE ^ i)))
            .collect();
        let mut spots = Vec::new();
        for spot in 0..tier.spots {
            let (x, z) = Self::spot(tier, c, spot);
            let mut sample = [ColumnSample::default()];
            model.sample(&[[x, z]], GROUND, &mut sample);
            let [ground] = sample;
            if ground.water_level > ground.height
                || ground.height <= crate::as_f32(self.depths.sea_level)
            {
                continue;
            }
            model.sample(&[[x, z]], CLIMATE, &mut sample);
            let [column] = sample;
            let landform = model.landform_name(column.landform);
            let mix = self.province(model, x, z);
            let chances: Vec<f64> = tier
                .members
                .iter()
                .zip(&gates)
                .map(|(&m, &gate)| {
                    let member = &self.members[m];
                    if own.contains(&member.index) {
                        return 0.0;
                    }
                    let chance =
                        member.kind.weight(&mix, &column, landform).clamp(0.0, 1.0) * member.factor;
                    if gate < chance { chance } else { 0.0 }
                })
                .collect();
            spots.push((spot, (x, z), mix.dominant(), chances));
        }
        let try_member = |i: usize, (x, z): (i32, i32), character: Character| {
            let member = &self.members[tier.members[i]];
            let crowded = near.iter().any(|&(kind, nx, nz)| {
                kind == member.index && f64::from(nx - x).hypot(f64::from(nz - z)) < LEGENDARY_APART
            });
            if crowded {
                return None;
            }
            self.fit(model, member, c, (x, z), character)
        };
        // The kinds as they fit, a few per spot.
        let mut left = Vec::with_capacity(spots.len());
        for (spot, at, character, chances) in &spots {
            let mut chances = chances.clone();
            for attempt in 0..TRIES {
                let Some(i) = pick(
                    &chances,
                    hash::unit(mix64(c.seed ^ PICK ^ (spot * TRIES + attempt))),
                ) else {
                    break;
                };
                chances[i] = 0.0;
                if let Some(sited) = try_member(i, *at, *character) {
                    return Some(sited);
                }
            }
            left.push((*spot, *at, *character, chances));
        }
        // The fallback: every kind left that the province allows.
        for (spot, at, character, mut chances) in left {
            let mut draw = 0;
            while let Some(i) = pick(
                &chances,
                hash::unit(mix64(c.seed ^ FALLBACK ^ (spot << 8 | draw))),
            ) {
                draw += 1;
                chances[i] = 0.0;
                if let Some(sited) = try_member(i, at, character) {
                    return Some(sited);
                }
            }
        }
        None
    }
}
