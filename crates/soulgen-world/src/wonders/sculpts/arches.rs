//! Giant arches and natural bridges (T2): a rock [`Arch`] of 30–90 blocks span across the
//! deepest valley at its wonder, its feet merged into the ground on either side. Rivers flow
//! below unchanged: neither foot stands in water and its underside keeps clear of the ground or
//! water in the middle.

use std::f32::consts::PI;

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::sculpt::Sculpture;

use super::shapes::Arch;
use super::{Built, Shapes, Wonder, between, unit};

/// The kinds drawn as giant arches.
const KINDS: [&str; 1] = ["giant_arches"];
/// Highest Y of an arch's top.
const MAX_TOP: f32 = 228.0;
/// Directions across its wonder an arch tries.
const DIRECTIONS: usize = 8;
/// Least air below the arch's top over the ground or water in the middle.
const HEADROOM: f32 = 8.0;
/// Shares of its size an arch tries as its span.
const SPANS: [f32; 3] = [1.0, 0.75, 0.5];
/// Shortest span.
const MIN_SPAN: f32 = 24.0;
/// How far its feet sink below the lower ground at them.
const SUNK: f32 = 3.0;

/// The giant arches of the enabled arch kinds.
#[derive(Debug)]
pub(super) struct Arches {
    built: Built,
}

impl Arches {
    /// The arches of `siting`'s arch kinds; `None` if none is enabled.
    pub(super) fn new(siting: &std::sync::Arc<super::Siting>) -> Option<Self> {
        Some(Self {
            built: Built::new(siting, &KINDS)?,
        })
    }
}

impl Shapes for Arches {
    fn name(&self) -> &'static str {
        KINDS[0]
    }

    fn tile(&self, area: [i32; 4], model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
        self.built.tile(area, model, out, build);
    }

    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32 {
        Arch::of(&sculpture.params).depth_at(pos, super::phase(sculpture.seed))
    }
}

/// The arch of wonder `w`, spanning its size across the deepest valley through its centre;
/// where no direction has firm ground for its feet, a shorter span may.
fn build(w: &Wonder, model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
    let span = crate::as_f32(w.size);
    if let Some(arch) = SPANS
        .iter()
        .map(|share| (span * share).max(MIN_SPAN) / 2.0)
        .find_map(|half| arch(w, model, half))
    {
        out.push(arch.sculpture(w.seed));
    }
}

/// The arch of wonder `w` with half the span `half`, if its feet find firm ground.
fn arch(w: &Wonder, model: &dyn WorldModel, half: f32) -> Option<Arch> {
    let thickness = between(w.seed, 1, 4.0, 5.0) + half * 0.04;
    let (cx, cz) = (crate::as_f32(w.x) + 0.5, crate::as_f32(w.z) + 0.5);
    let start = unit(w.seed, 2) * PI;
    let mut best: Option<(f32, f32, f32, f32)> = None;
    for k in 0..DIRECTIONS {
        let angle = start + super::small(k) * PI / super::small(DIRECTIONS);
        let (sin, cos) = angle.sin_cos();
        let at = |d: f32| {
            [
                super::block(f64::from(cx + d * cos)),
                super::block(f64::from(cz + d * sin)),
            ]
        };
        let inner = half - thickness;
        let positions = [at(0.0), at(half), at(-half), at(inner), at(-inner)];
        let mut s = [ColumnSample::default(); 5];
        model.sample(
            &positions,
            FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River, Field::Site]),
            &mut s,
        );
        let [middle, feet @ ..] = s;
        let firm = feet
            .iter()
            .all(|f| f.water_level <= f.height - 1.0 && f.river <= 0.0 && f.site <= 0.0);
        if !firm {
            continue;
        }
        let low = s[1].height.min(s[2].height);
        let floor = middle.height.max(middle.water_level);
        let score = low - floor + 4.0 * unit(w.seed, 3 + u64::try_from(k).unwrap_or(0));
        if best.is_none_or(|b| score > b.0) {
            best = Some((score, angle, low, floor));
        }
    }
    let (_, angle, low, floor) = best?;
    let base = (low - SUNK).floor();
    let rise = (half * between(w.seed, 12, 0.55, 1.05))
        .max(floor + HEADROOM + thickness - base)
        .min(MAX_TOP - 3.0 - thickness - base);
    if rise < half * 0.45 || rise - thickness < floor + HEADROOM - base {
        return None;
    }
    Some(Arch {
        base: [cx, base, cz],
        half_span: half,
        rise,
        angle,
        thickness,
        width: thickness * between(w.seed, 13, 1.2, 1.6),
    })
}
