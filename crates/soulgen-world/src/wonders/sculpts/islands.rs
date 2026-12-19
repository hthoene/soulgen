//! Floating islands (T1): groups of 2–7 islands 40–100 blocks above meadows and forests, the
//! legendary archipelago of 20 and more. Each island is a [`Lens`]: a domed top that wears the
//! biome's ground, a jagged cone of rock below. The largest islands pour a waterfall over their
//! rim ([`super::IslandFalls`]).
//!
//! Islands stand only over dry land without rivers or structure sites (a structure would start
//! on the island) and never over one another, so a waterfall falls free to the ground.

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::sculpt::Sculpture;
use soulgen_noise::hash::mix64;

use super::shapes::Lens;
use super::{Built, Shapes, Wonder, between, unit};

/// The kinds drawn as floating islands.
const KINDS: [&str; 2] = ["floating_islands", "floating_archipelago"];
/// Highest Y of an island's top: Vanilla's slide fades the terrain away from Y 240.
const MAX_TOP: f32 = 228.0;
/// Least air between an island's lowest point and the ground below.
const CLEARANCE: f32 = 14.0;
/// Least room between two islands of a group, blocks.
const APART: f32 = 5.0;
/// Places an island tries.
const TRIES: u64 = 16;
/// Smallest island with a waterfall (radius).
const FALL_RADIUS: f32 = 9.0;
/// Columns sampled per island: its centre, 8 around its rim and its waterfall.
const SAMPLES: usize = 10;

/// The floating islands of the enabled island kinds.
#[derive(Debug)]
pub(super) struct Islands {
    built: Built,
    archipelago: Option<u16>,
}

impl Islands {
    /// The islands of `siting`'s island kinds; `None` if none is enabled.
    pub(super) fn new(siting: &std::sync::Arc<super::Siting>) -> Option<Self> {
        Some(Self {
            built: Built::new(siting, &KINDS)?,
            archipelago: siting.enabled(KINDS[1]),
        })
    }

    /// The islands of wonder `w`.
    fn build(&self, w: &Wonder, model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
        let legendary = Some(w.kind) == self.archipelago;
        let count = if legendary {
            20.0 + 12.0 * unit(w.seed, 1)
        } else {
            2.0 + 6.0 * unit(w.seed, 1)
        };
        let spread = crate::as_f32(w.size) / 2.0;
        let footprint = crate::as_f32(w.radius);
        let largest = if legendary {
            between(w.seed, 2, 14.0, 22.0)
        } else {
            between(
                w.seed,
                2,
                FALL_RADIUS,
                (spread * 0.4).clamp(FALL_RADIUS + 1.0, 20.0),
            )
        };
        let smaller = (largest * 0.8).min(spread * 0.3).max(6.0);
        let falls = if legendary { 3 } else { 1 };
        let mut discs: Vec<([f32; 2], f32)> = Vec::new();
        for i in 0..super::whole(count) {
            let seed = mix64(w.seed ^ (i + 1).wrapping_mul(0x9e37_79b9));
            let radius = if i == 0 {
                largest
            } else {
                between(seed, 3, 5.0, smaller)
            };
            let fall = discs.len() < falls && radius >= FALL_RADIUS;
            let island = (0..TRIES).find_map(|t| {
                let salt = t * 16;
                let angle = between(seed, salt + 4, 0.0, std::f32::consts::TAU);
                let room = (spread - radius).max(0.0);
                let dist = if i == 0 {
                    room * 0.3 * unit(seed, salt + 5)
                } else {
                    room * unit(seed, salt + 5).sqrt()
                };
                let mut centre = [
                    crate::as_f32(w.x) + dist * angle.cos(),
                    crate::as_f32(w.z) + dist * angle.sin(),
                ];
                let lens = Lens {
                    centre: [0.0; 3],
                    radius,
                    dome: between(seed, salt + 6, 1.5, 2.0 + radius * 0.3),
                    depth: (radius * between(seed, salt + 7, 1.1, 1.9)).max(12.0),
                    phase: between(seed, salt + 8, 0.0, 100.0),
                    fall: if fall {
                        match seed % 4 {
                            0 => 1.0,
                            1 => 2.0,
                            2 => 3.0,
                            _ => 4.0,
                        }
                    } else {
                        0.0
                    },
                };
                if fall {
                    centre = mid_chunk(&lens, centre);
                }
                let from_middle =
                    (centre[0] - crate::as_f32(w.x)).hypot(centre[1] - crate::as_f32(w.z));
                let apart = discs
                    .iter()
                    .all(|(c, r)| (c[0] - centre[0]).hypot(c[1] - centre[1]) >= r + radius + APART);
                if from_middle + radius * 1.1 > footprint || !apart {
                    return None;
                }
                let ground = ground(model, &lens, centre)?;
                let above = between(seed, salt + 9, 40.0, 100.0).max(lens.depth + 6.5 + CLEARANCE);
                let rim = (ground + above).min(MAX_TOP - 3.0 - lens.dome);
                if rim - lens.depth - 6.5 < ground + CLEARANCE {
                    return None;
                }
                Some(Lens {
                    centre: [centre[0], rim.floor(), centre[1]],
                    ..lens
                })
            });
            if let Some(lens) = island {
                discs.push(([lens.centre[0], lens.centre[2]], radius));
                out.push(lens.sculpture(seed));
            }
        }
    }
}

impl Shapes for Islands {
    fn name(&self) -> &'static str {
        KINDS[0]
    }

    fn tile(&self, area: [i32; 4], model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
        self.built
            .tile(area, model, out, |w, model, out| self.build(w, model, out));
    }

    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32 {
        Lens::of(&sculpture.params).depth_at(pos)
    }
}

/// The direction of a waterfall `fall` (east, west, south, north), `(0, 0)` for none.
pub(super) fn direction(fall: f32) -> (i32, i32) {
    match super::whole(fall) {
        1 => (1, 0),
        2 => (-1, 0),
        3 => (0, 1),
        4 => (0, -1),
        _ => (0, 0),
    }
}

/// Blocks from an island's centre to the column its waterfall drops down, as the shape draws
/// its rim (before the host's interpolation moves it a little).
pub(super) fn fall_distance(lens: &Lens) -> f32 {
    let (dx, dz) = direction(lens.fall);
    let swing = 1.0 + 0.1 * (crate::as_f32(dz).atan2(crate::as_f32(dx)) * 3.0 + lens.phase).sin();
    lens.radius * swing + 1.0
}

/// `centre` moved by up to 8 blocks so the island's waterfall drops in the middle of a chunk:
/// the hook placing it sees only its chunk.
fn mid_chunk(lens: &Lens, centre: [f32; 2]) -> [f32; 2] {
    let (dx, dz) = direction(lens.fall);
    let reach = fall_distance(lens);
    let fall = [
        centre[0] + reach * crate::as_f32(dx),
        centre[1] + reach * crate::as_f32(dz),
    ];
    let shift = |v: f32| 8.0 - v.floor().rem_euclid(16.0);
    [
        centre[0].floor() + shift(fall[0]) + 0.5,
        centre[1].floor() + shift(fall[1]) + 0.5,
    ]
}

/// The highest ground below an island of `lens` at `centre`, if it is all dry land without
/// rivers or structure sites.
fn ground(model: &dyn WorldModel, lens: &Lens, centre: [f32; 2]) -> Option<f32> {
    let r = lens.radius + 2.0;
    let mut positions = [[0, 0]; SAMPLES];
    for (k, p) in positions.iter_mut().enumerate() {
        let (ox, oz) = match k {
            0 => (0.0, 0.0),
            9 => {
                let (dx, dz) = direction(lens.fall);
                let d = fall_distance(lens);
                (d * crate::as_f32(dx), d * crate::as_f32(dz))
            }
            _ => {
                let a = super::small(k - 1) * std::f32::consts::FRAC_PI_4;
                (r * a.cos(), r * a.sin())
            }
        };
        *p = [
            super::block(f64::from(centre[0] + ox)),
            super::block(f64::from(centre[1] + oz)),
        ];
    }
    let mut out = [ColumnSample::default(); SAMPLES];
    model.sample(
        &positions,
        FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River, Field::Site]),
        &mut out,
    );
    out.iter()
        .all(|s| s.water_level <= s.height - 1.0 && s.river <= 0.0 && s.site <= 0.0)
        .then(|| out.iter().map(|s| s.height).fold(f32::MIN, f32::max))
}
