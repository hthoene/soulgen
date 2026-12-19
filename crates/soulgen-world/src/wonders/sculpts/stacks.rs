//! Sea stacks, sea arches and skerries (T4): groups of rock [`Pillar`]s 15–40 blocks above the
//! sea off a coast, low skerries in the surf between them and now and then an [`Arch`] joining
//! two stacks. Only in shallow water (up to 20 blocks deep), so ocean monuments in deep ocean
//! are never touched; the sea around them is the aquifers'.

use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::sculpt::Sculpture;
use soulgen_noise::hash::mix64;

use super::shapes::{Arch, Pillar};
use super::{Built, Shapes, Wonder, between, unit};

/// The kinds drawn as sea stacks.
const KINDS: [&str; 1] = ["sea_stacks"];
/// Deepest water a stack stands in.
const DEEPEST: f32 = 20.0;
/// Least room between two stacks.
const APART: f32 = 3.0;
/// Places a stack tries.
const TRIES: u64 = 6;
/// Share of groups with a sea arch.
const ARCHES: f32 = 0.5;
/// Seeds of arches are odd, of pillars even.
const ARCH_BIT: u64 = 1;

/// The sea stacks of the enabled stack kinds.
#[derive(Debug)]
pub(super) struct Stacks {
    built: Built,
}

impl Stacks {
    /// The stacks of `siting`'s stack kinds; `None` if none is enabled.
    pub(super) fn new(siting: &std::sync::Arc<super::Siting>) -> Option<Self> {
        Some(Self {
            built: Built::new(siting, &KINDS)?,
        })
    }
}

impl Shapes for Stacks {
    fn name(&self) -> &'static str {
        KINDS[0]
    }

    fn tile(&self, area: [i32; 4], model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
        self.built.tile(area, model, out, build);
    }

    fn shape(&self, sculpture: &Sculpture, pos: [f32; 3]) -> f32 {
        if sculpture.seed & ARCH_BIT == ARCH_BIT {
            Arch::of(&sculpture.params).depth_at(pos, super::phase(sculpture.seed))
        } else {
            Pillar::of(&sculpture.params).depth_at(pos)
        }
    }
}

/// The stacks, skerries and arch of wonder `w`.
fn build(w: &Wonder, model: &dyn WorldModel, out: &mut Vec<Sculpture>) {
    let sea = crate::as_f32(model.sea_level());
    let spread = crate::as_f32(w.size) / 2.0;
    let footprint = crate::as_f32(w.radius);
    let (wx, wz) = (crate::as_f32(w.x), crate::as_f32(w.z));
    let stacks = 3 + super::whole(6.0 * unit(w.seed, 1));
    let skerries = super::whole(4.0 * unit(w.seed, 2));
    let mut placed: Vec<Pillar> = Vec::new();
    for i in 0..stacks + skerries {
        let seed = mix64(w.seed ^ (i + 1).wrapping_mul(0x632b_e59b)) & !ARCH_BIT;
        let skerry = i >= stacks;
        let radius = if skerry {
            between(seed, 3, 3.0, 5.5)
        } else {
            between(seed, 3, 3.5, 7.0)
        };
        let rise = if skerry {
            between(seed, 4, 1.0, 3.0)
        } else {
            between(seed, 4, 15.0, 40.0).min(radius * 7.0)
        };
        let pillar = (0..TRIES).find_map(|t| {
            let salt = t * 8;
            let angle = between(seed, salt + 5, 0.0, std::f32::consts::TAU);
            let dist = (spread - radius).max(0.0) * unit(seed, salt + 6).sqrt();
            let (x, z) = (wx + dist * angle.cos(), wz + dist * angle.sin());
            let apart = placed
                .iter()
                .all(|p| (p.foot[0] - x).hypot(p.foot[2] - z) >= p.radius + radius + APART);
            if dist + radius > footprint || !apart {
                return None;
            }
            let floor = sea_floor(model, [x, z], radius, sea)?;
            Some(Pillar {
                foot: [x, floor - 6.0, z],
                radius,
                top: (sea + rise).floor(),
                phase: super::phase(seed),
            })
        });
        if let Some(pillar) = pillar {
            placed.push(pillar);
            out.push(pillar.sculpture(seed));
        }
    }
    if unit(w.seed, 7) < ARCHES
        && let Some(arch) = sea_arch(
            &placed[..placed
                .len()
                .min(usize::try_from(stacks).unwrap_or(usize::MAX))],
            sea,
            w.seed,
        )
    {
        out.push(arch.sculpture(w.seed | ARCH_BIT));
    }
}

/// The lowest sea floor below a stack of `radius` at `(x, z)`, if it stands in the sea, at most
/// [`DEEPEST`] deep, and no structure may start there.
fn sea_floor(model: &dyn WorldModel, [x, z]: [f32; 2], radius: f32, sea: f32) -> Option<f32> {
    let at = |dx: f32, dz: f32| {
        [
            super::block(f64::from(x + dx)),
            super::block(f64::from(z + dz)),
        ]
    };
    let positions = [
        at(0.0, 0.0),
        at(radius, 0.0),
        at(-radius, 0.0),
        at(0.0, radius),
        at(0.0, -radius),
    ];
    let mut s = [ColumnSample::default(); 5];
    model.sample(
        &positions,
        FieldSet::of(&[Field::Height, Field::WaterLevel, Field::Site]),
        &mut s,
    );
    let centre = s[0];
    let in_sea =
        (centre.water_level - sea).abs() < 0.5 && (1.0..=DEEPEST).contains(&(sea - centre.height));
    (in_sea && s.iter().all(|c| c.site <= 0.0))
        .then(|| s.iter().map(|c| c.height).fold(f32::MAX, f32::min))
}

/// An arch joining the two of `stacks` closest to 20 blocks apart, if two are 12 to 34 apart.
fn sea_arch(stacks: &[Pillar], sea: f32, seed: u64) -> Option<Arch> {
    let mut best: Option<(f32, &Pillar, &Pillar)> = None;
    for (i, a) in stacks.iter().enumerate() {
        for b in stacks.iter().skip(i + 1) {
            let d = (a.foot[0] - b.foot[0]).hypot(a.foot[2] - b.foot[2]);
            if (12.0..=34.0).contains(&d)
                && best.is_none_or(|(e, ..)| (d - 20.0).abs() < (e - 20.0).abs())
            {
                best = Some((d, a, b));
            }
        }
    }
    let (d, a, b) = best?;
    let thickness = (a.radius.min(b.radius) * 0.7).clamp(4.0, 6.0);
    let base = sea + 1.0;
    let rise = (a.top.min(b.top) - base - thickness - 1.0).min(d * 0.6);
    // Room to row below it.
    (rise - thickness >= 4.0).then(|| Arch {
        base: [
            f32::midpoint(a.foot[0], b.foot[0]),
            base,
            f32::midpoint(a.foot[2], b.foot[2]),
        ],
        half_span: d / 2.0,
        rise,
        angle: (b.foot[2] - a.foot[2]).atan2(b.foot[0] - a.foot[0]),
        thickness,
        width: thickness * between(seed, 9, 1.1, 1.4),
    })
}
