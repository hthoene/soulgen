//! Building the great caverns where the plan sites them: each kind's shape fitted to the
//! ground above it, with the passages that make it reachable on foot.
//!
//! Every highlight gets an **approach**: a passage climbing at a walkable grade from its floor
//! to a walk-in mouth on dry land, in the direction where it reaches the surface soonest, so
//! no cavern lies sealed in the rock and no route needs a drop. A site without such a way out,
//! with too little rock above it or with water where the cavern would open, builds nothing.
//! Builders read the world model a few hundred times per cavern, once: the plan caches what
//! they build.

use std::f64::consts::{PI, TAU};

use soulgen_core::cave::Opening;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};

use super::passage::Waypoint;
use super::{
    Abyss, Chasm, Funnel, Galleries, Hall, HallVariant, Part, Passage, Shaft, Shape, between, sub,
    unit, whole,
};

/// The steepest grade of an approach: walkable without jumping.
const GRADE: f64 = 0.42;
/// The longest approach, in blocks of run.
const REACH: f64 = 320.0;
/// Blocks between the columns an approach is probed at.
const PROBE: f64 = 12.0;
/// Rock left above a cavern's ceiling under dry land.
const ROOF: f64 = 12.0;
/// Rock left above a cavern's ceiling under water.
const WET_ROOF: f64 = 22.0;
/// The deepest a hall's floor lies below the ground above its centre: its approach climbs
/// that far.
const DEEPEST: f64 = 115.0;
/// Blocks of rock a sinkhole's chamber keeps under the ground at its rim.
const SINKHOLE_ROOF: f64 = 8.0;
/// Directions tried for an approach, a window or a sea cave.
const DIRECTIONS: usize = 12;
/// The shares of its radius a fitted roof reads the ground at, and at most how far apart.
const ROOF_RINGS: [f64; 5] = [0.3, 0.55, 0.75, 0.9, 1.05];
const FIT_STEP: f64 = 40.0;
/// The fields builders read.
const FIELDS: FieldSet =
    FieldSet::of(&[Field::Height, Field::WaterLevel, Field::River, Field::Site]);

/// The kinds of great caverns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Great {
    /// C1: a great hall (its variant drawn per site).
    Hall,
    /// C2: a chasm.
    Chasm,
    /// C3: a shaft linking cave levels.
    Shaft,
    /// C4: stacked karst galleries.
    Galleries,
    /// C5: a hall inside a mountain with windows in its flanks.
    MountainHall,
    /// C6: a walk-in mouth leading into a passage and a chamber.
    Mouth,
    /// C7: a sinkhole over a chamber.
    Sinkhole,
    /// C8: a sea cave in a coastal cliff.
    SeaCave,
}

/// How a hall is built: what the plan's kinds may choose beyond the great halls' defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HallSpec {
    /// Its variant, drawn per site if `None`.
    pub(crate) variant: Option<HallVariant>,
    /// Its height in blocks, drawn from its size if `None`.
    pub(crate) height: Option<f64>,
    /// Whether it lies inside a mountain, entered through windows in its flanks, rather than
    /// through an approach.
    pub(crate) mountain: bool,
    /// Whether its roof follows the ground over it ring by ring (a dome fitted under a
    /// mountain's slopes) rather than the lowest ground around it; a fitted mountain hall
    /// without windows climbs out through an approach.
    pub(crate) fitted: bool,
    /// Whether it may get a light shaft.
    pub(crate) light: bool,
}

impl HallSpec {
    /// A great hall of `variant` (drawn if `None`).
    pub(crate) const fn great(variant: Option<HallVariant>) -> Self {
        Self {
            variant,
            height: None,
            mountain: false,
            fitted: false,
            light: true,
        }
    }
}

/// Where the plan put a cavern and what it drew for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Site {
    /// Column of its centre.
    pub(crate) x: f64,
    /// Column of its centre.
    pub(crate) z: f64,
    /// Y the plan chose for it (its layer); builders keep their rock above.
    pub(crate) y: f64,
    /// Its size, in blocks (across for halls, long for chasms, ...).
    pub(crate) size: f64,
    /// Everything else random about it.
    pub(crate) seed: u64,
}

/// One column of the ground as builders see it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ground {
    height: f64,
    water: f64,
    river: f64,
    site: f64,
}

impl Ground {
    /// Whether the column is dry land a mouth may open on.
    fn dry(&self) -> bool {
        self.water <= self.height - 1.0 && self.river <= 0.0 && self.site <= 0.0
    }

    /// The highest a cavern's ceiling may reach below it.
    fn ceiling_limit(&self) -> f64 {
        if self.water > self.height - 1.0 || self.river > 0.0 {
            self.height - WET_ROOF
        } else {
            self.height - ROOF
        }
    }
}

/// The world model, read one column at a time.
struct Probe<'a> {
    model: &'a dyn WorldModel,
    sea: f64,
}

impl Probe<'_> {
    fn at(&self, x: f64, z: f64) -> Ground {
        let mut out = [ColumnSample::default()];
        self.model.sample(&[[block(x), block(z)]], FIELDS, &mut out);
        let s = out[0];
        Ground {
            height: f64::from(s.height),
            water: f64::from(s.water_level),
            river: f64::from(s.river),
            site: f64::from(s.site),
        }
    }

    /// The lowest ceiling limit over a ring of `radius` around `(x, z)` and its centre.
    fn ceiling_limit(&self, x: f64, z: f64, radius: f64) -> f64 {
        let mut limit = self.at(x, z).ceiling_limit();
        for k in 0..8 {
            for r in [radius * 0.5, radius] {
                let a = TAU * super::count(k) / 8.0;
                limit = limit.min(self.at(x + r * a.cos(), z + r * a.sin()).ceiling_limit());
            }
        }
        limit
    }
}

/// The shape of a `kind` cavern at `site`, or `None` if the ground there leaves no room.
pub(crate) fn build(kind: Great, site: &Site, model: &dyn WorldModel) -> Option<Shape> {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    let parts = match kind {
        Great::Hall => hall(site, &probe, HallSpec::great(None))?,
        Great::MountainHall => hall(
            site,
            &probe,
            HallSpec {
                mountain: true,
                ..HallSpec::great(None)
            },
        )?,
        Great::Chasm => chasm(site, &probe)?,
        Great::Shaft => shaft(site, &probe)?,
        Great::Galleries => galleries(site, &probe)?,
        Great::Mouth => mouth(site, &probe)?,
        Great::Sinkhole => sinkhole(site, &probe)?,
        Great::SeaCave => sea_cave(site, &probe)?,
    };
    let openings = openings(&parts, &probe);
    Some(Shape::new(parts, openings))
}

/// The shape of `parts` on `model`, with where they open to the sky.
pub(crate) fn shape(parts: Vec<Part>, model: &dyn WorldModel) -> Shape {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    let openings = openings(&parts, &probe);
    Shape::new(parts, openings)
}

/// The ground at `(x, z)` of `model`: its height, whether a mouth may open on it, and the
/// highest a cavern's ceiling may reach below it.
pub(crate) fn ground(model: &dyn WorldModel, x: f64, z: f64) -> (f64, bool, f64) {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    let g = probe.at(x, z);
    (
        g.height,
        g.dry() && g.height > probe.sea + 1.0,
        g.ceiling_limit(),
    )
}

/// Whether a surface river runs at `(x, z)` of `model`.
pub(crate) fn river_at(model: &dyn WorldModel, x: f64, z: f64) -> bool {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    probe.at(x, z).river > 0.0
}

/// An approach from `(from, y)` (`start` blocks out from it) up to a walk-in mouth on dry land
/// of `model`, as the great halls get.
pub(crate) fn approach_on(
    from: [f64; 2],
    start: f64,
    y: f64,
    model: &dyn WorldModel,
    seed: u64,
) -> Option<Passage> {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    approach(from, start, y, &probe, seed)
}

/// Where `parts` open to the sky: passage ends at or above the ground, shafts reaching above
/// it, funnels.
fn openings(parts: &[Part], probe: &Probe<'_>) -> Vec<Opening> {
    let mut out = Vec::new();
    let mut add = |x: f64, z: f64, radius: f64, y: f64| {
        out.push(Opening {
            x: block(x),
            z: block(z),
            radius: block(radius.max(1.0)),
            y: block(y),
        });
    };
    for part in parts {
        match part {
            Part::Passage(p) => {
                for end in [p.points().first(), p.points().last()]
                    .into_iter()
                    .flatten()
                {
                    let g = probe.at(end[0], end[2]);
                    if g.height <= end[1] + end[4] {
                        add(end[0], end[2], end[3], g.height);
                    }
                }
            }
            Part::Shaft(s) => {
                let [x, z] = s.axis();
                let g = probe.at(x, z);
                if s.top() > g.height {
                    add(x, z, s.radius(), g.height);
                }
            }
            Part::Funnel(f) => {
                let [x, z] = f.centre();
                add(x, z, f.radius(), f.rim());
            }
            _ => {}
        }
    }
    out
}

/// A great hall of `variant` (drawn if `None`) with its approach and, now and then, a light
/// shaft: the cavern other kinds fill (mushroom caverns, dripstone cathedrals, ...).
pub(crate) fn build_hall(
    site: &Site,
    model: &dyn WorldModel,
    variant: Option<HallVariant>,
) -> Option<Shape> {
    build_spec(site, model, HallSpec::great(variant))
}

/// A hall as `spec` asks, with its approach or windows.
pub(crate) fn build_spec(site: &Site, model: &dyn WorldModel, spec: HallSpec) -> Option<Shape> {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    let parts = hall(site, &probe, spec)?;
    let openings = openings(&parts, &probe);
    Some(Shape::new(parts, openings))
}

/// A great hall with its approach and, now and then, a light shaft; a mountain hall with
/// windows in the flanks where the mountain falls away.
fn hall(site: &Site, probe: &Probe<'_>, spec: HallSpec) -> Option<Vec<Part>> {
    let HallSpec {
        variant,
        mountain,
        light,
        ..
    } = spec;
    let seed = site.seed;
    let size = site.size;
    let height = spec
        .height
        .unwrap_or_else(|| (size * between(seed, 40, 0.3, 0.5)).clamp(25.0, 70.0));
    let roof = if spec.fitted {
        fitted_roof(site, probe, height)
    } else {
        probe.ceiling_limit(site.x, site.z, size * 0.55) - 1.15 * height - 4.0
    };
    let floor = if mountain {
        // As high in the mountain as its roof allows: above the valleys around.
        roof
    } else {
        // Under high ground it rises, so its approach still reaches the surface.
        let above = probe.at(site.x, site.z).height;
        site.y.max(above - DEEPEST).min(roof)
    };
    if floor < probe.sea - 140.0 || (mountain && floor < probe.sea + 4.0) {
        return None;
    }
    let variant = variant.unwrap_or(match whole(between(seed, 41, 0.0, 3.99)) {
        0 => HallVariant::Plain,
        1 => HallVariant::Columns,
        2 => HallVariant::Bridge,
        _ => HallVariant::Terraced,
    });
    let hall = Hall::new(
        [site.x, site.z],
        floor,
        size,
        height,
        variant,
        sub(seed, 42),
    );
    let mut parts = Vec::with_capacity(6);
    if mountain {
        let windows = windows(&hall, probe, seed);
        if windows.is_empty() {
            // A hall fitted under a peak lies too high for windows: it climbs out instead.
            if !spec.fitted {
                return None;
            }
            parts.push(Part::Passage(approach(
                [site.x, site.z],
                hall.radii()[1] * 0.7,
                hall.floor() + 2.0,
                probe,
                seed,
            )?));
        }
        parts.extend(windows.into_iter().map(Part::Passage));
    } else {
        parts.push(Part::Passage(approach(
            [site.x, site.z],
            hall.radii()[1] * 0.7,
            hall.floor() + 2.0,
            probe,
            seed,
        )?));
        if light
            && unit(seed, 43) < 0.35
            && let Some(light) = light_shaft(&hall, probe, seed)
        {
            parts.push(Part::Shaft(light));
        }
    }
    parts.push(Part::Hall(hall));
    Some(parts)
}

/// The highest floor of a hall `height` high under the ground at `site`, its dome fitted ring by
/// ring under the ground above: under a mountain it rises into the peak.
fn fitted_roof(site: &Site, probe: &Probe<'_>, height: f64) -> f64 {
    let a = site.size / 2.0;
    let mut floor = probe.at(site.x, site.z).ceiling_limit() - 1.15 * height - 4.0;
    // A vast hall reads its ground in even rings and directions no further apart than
    // `FIT_STEP`, so no valley slips between them.
    let rings = whole((ROOF_RINGS[4] * a / FIT_STEP).ceil()).max(ROOF_RINGS.len());
    for i in 1..=rings {
        let rho = if rings == ROOF_RINGS.len() {
            ROOF_RINGS[i - 1]
        } else {
            ROOF_RINGS[4] * super::count(i) / super::count(rings)
        };
        // The dome's ceiling at this share of the radius (as `Hall` draws it), with room for its
        // roughness and the warp of its outline.
        let dome = (1.0 - (rho * 0.85_f64).powi(2)).max(0.0).powf(0.45);
        let r = rho * a;
        let directions = whole((TAU * r / FIT_STEP).ceil()).max(DIRECTIONS);
        for k in 0..directions {
            let angle = TAU * super::count(k) / super::count(directions);
            let g = probe.at(site.x + r * angle.cos(), site.z + r * angle.sin());
            floor = floor.min(g.ceiling_limit() - height * (dome + 0.15) - 4.0);
        }
    }
    floor
}

/// A passage climbing from `(from, y)` (`start` blocks out from it, inside the cavern) at a
/// walkable grade to a mouth on dry land, in the direction where it reaches the surface first;
/// `None` if none does within [`REACH`].
fn approach(from: [f64; 2], start: f64, y: f64, probe: &Probe<'_>, seed: u64) -> Option<Passage> {
    let first = TAU * unit(seed, 50);
    let mut best: Option<(f64, f64, f64)> = None;
    for k in 0..DIRECTIONS {
        let angle = first + TAU * super::count(k) / super::count(DIRECTIONS);
        let (c, s) = (angle.cos(), angle.sin());
        let mut run = 0.0;
        // A direction reaching the surface no sooner than the best one cannot replace it.
        while run <= REACH && best.is_none_or(|b| run < b.1) {
            let r = start + run;
            let g = probe.at(from[0] + r * c, from[1] + r * s);
            let floor = y + GRADE * run;
            if floor + 2.0 >= g.height {
                if g.dry() && g.height > probe.sea + 1.0 && best.is_none_or(|b| run < b.1) {
                    best = Some((angle, run, g.height));
                }
                break;
            }
            // Under water the passage needs a thick roof.
            if !g.dry() && floor + 12.0 > g.ceiling_limit() {
                break;
            }
            run += PROBE;
        }
    }
    let (angle, run, _) = best?;
    let mut points: Vec<Waypoint> = Vec::with_capacity(8);
    let legs = 3 + whole(run / 60.0);
    let wander = between(seed, 51, 0.15, 0.35);
    for i in 0..=legs {
        let t = super::count(i) / super::count(legs);
        let bend = wander * (PI * t).sin() * super::noise1(sub(seed, 52), t, 0.5);
        let a = angle + bend;
        let r = start + t * (run + 10.0);
        let mouth = t > 0.9;
        points.push([
            from[0] + r * a.cos(),
            y + GRADE * t * run,
            from[1] + r * a.sin(),
            if mouth {
                between(seed, 53, 4.0, 11.0)
            } else {
                between(sub(seed, 54 + i as u64), 1, 3.0, 5.0)
            },
            if mouth {
                between(seed, 55, 9.0, 16.0)
            } else {
                between(sub(seed, 56 + i as u64), 1, 7.0, 10.0)
            },
        ]);
    }
    Some(Passage::new(points, sub(seed, 57)))
}

/// A light shaft from the ground down into `hall`'s ceiling, where the ground above is dry.
fn light_shaft(hall: &Hall, probe: &Probe<'_>, seed: u64) -> Option<Shaft> {
    let [cx, cz] = hall.centre();
    let r = hall.radii()[1] * between(seed, 60, 0.0, 0.45);
    let a = TAU * unit(seed, 61);
    let (x, z) = (cx + r * a.cos(), cz + r * a.sin());
    let g = probe.at(x, z);
    let (_, ceiling) = hall.span(x, z)?;
    let ring_dry = (0..6).all(|k| {
        let b = TAU * super::count(k) / 6.0;
        probe.at(x + 9.0 * b.cos(), z + 9.0 * b.sin()).dry()
    });
    (g.dry() && ring_dry && g.height - ceiling < 70.0).then(|| {
        Shaft::new(
            [x, z],
            [ceiling - 6.0, g.height + 8.0],
            between(seed, 62, 5.0, 7.0),
            0.0,
            sub(seed, 63),
        )
    })
}

/// Windows from a mountain hall out through its flanks where the ground outside lies below
/// its floor: one to three, the first doubling as its entrance.
fn windows(hall: &Hall, probe: &Probe<'_>, seed: u64) -> Vec<Passage> {
    let [cx, cz] = hall.centre();
    let floor = hall.floor() + 2.0;
    let start = hall.radii()[1] * 0.6;
    let first = TAU * unit(seed, 70);
    let want = 1 + whole(between(seed, 71, 0.0, 2.99));
    let mut out = Vec::new();
    let mut used: Vec<f64> = Vec::new();
    for k in 0..DIRECTIONS {
        if out.len() >= want {
            break;
        }
        let angle = first + TAU * super::count(k) / super::count(DIRECTIONS);
        if used.iter().any(|u| angle_between(*u, angle) < 0.9) {
            continue;
        }
        let (c, s) = (angle.cos(), angle.sin());
        let mut r = start;
        while r < start + 160.0 {
            let g = probe.at(cx + r * c, cz + r * s);
            if g.height < floor + 1.0 {
                if g.dry() || g.height > g.water + 1.0 {
                    let ws = sub(seed, 72 + k as u64);
                    let half = between(ws, 1, 4.0, 8.0);
                    let tall = between(ws, 2, 8.0, 15.0);
                    out.push(Passage::new(
                        vec![
                            [
                                cx + start * 0.5 * c,
                                floor,
                                cz + start * 0.5 * s,
                                half,
                                tall,
                            ],
                            [
                                cx + (r + 8.0) * c,
                                floor + 1.0,
                                cz + (r + 8.0) * s,
                                half * 1.3,
                                tall,
                            ],
                        ],
                        ws,
                    ));
                    used.push(angle);
                }
                break;
            }
            r += PROBE;
        }
    }
    out
}

/// A chasm along the site's axis, its rim below the rock's roof or, now and then, open to the
/// sky as a gorge; an approach climbs from one of its ends.
fn chasm(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let length = site.size;
    let angle = TAU * unit(seed, 80);
    let width = between(seed, 81, 8.0, 20.0);
    let depth = between(seed, 82, 40.0, 90.0);
    let start = [
        site.x - 0.5 * length * angle.cos(),
        site.z - 0.5 * length * angle.sin(),
    ];
    // Probe along the axis: the lowest roof and whether all of it is dry.
    let mut limit = f64::INFINITY;
    let (mut low, mut high, mut dry) = (f64::INFINITY, f64::NEG_INFINITY, true);
    for i in 0..=16 {
        let t = super::count(i) / 16.0;
        let g = probe.at(
            start[0] + t * length * angle.cos(),
            start[1] + t * length * angle.sin(),
        );
        limit = limit.min(g.ceiling_limit());
        low = low.min(g.height);
        high = high.max(g.height);
        dry &= g.dry();
    }
    let gorge = dry && high - low < 24.0 && unit(seed, 83) < 0.2;
    let (top, sky) = if gorge {
        (low - 1.0, Some(high + 12.0))
    } else {
        (site.y.min(limit - 14.0), None)
    };
    if top - depth < probe.sea - 120.0 {
        return None;
    }
    let chasm = Chasm::new(
        start,
        angle,
        [length, width, depth],
        top,
        sky,
        sub(seed, 84),
    );
    let mut parts = Vec::with_capacity(2);
    if !gorge {
        let end = chasm.end(if unit(seed, 85) < 0.5 { 0.0 } else { 1.0 });
        parts.push(Part::Passage(approach(end, 0.0, top, probe, seed)?));
    }
    parts.push(Part::Chasm(chasm));
    Some(parts)
}

/// A shaft with a spiral ledge linking a chamber at its foot to a gallery at its top, which
/// climbs on to the surface.
fn shaft(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let depth = site.size.clamp(20.0, 60.0);
    let limit = probe.ceiling_limit(site.x, site.z, 30.0);
    let top = site.y.min(limit - 10.0);
    let bottom = top - depth;
    let radius = between(seed, 90, 6.0, 9.0);
    let shaft = Shaft::new(
        [site.x, site.z],
        [bottom, top + 4.0],
        radius,
        between(seed, 91, 13.0, 17.0),
        sub(seed, 92),
    );
    let chamber = Hall::new(
        [site.x, site.z],
        bottom,
        between(seed, 93, 30.0, 50.0),
        between(seed, 94, 14.0, 20.0),
        HallVariant::Plain,
        sub(seed, 95),
    );
    let approach = approach([site.x, site.z], 0.0, top, probe, seed)?;
    Some(vec![
        Part::Passage(approach),
        Part::Shaft(shaft),
        Part::Hall(chamber),
    ])
}

/// Stacked karst galleries round a collapsed hall that joins their levels, an approach from
/// the top level.
fn galleries(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let radius = site.size / 2.0;
    let levels = 2 + whole(between(seed, 100, 0.0, 2.99));
    let spacing = between(seed, 101, 18.0, 23.0);
    let limit = probe.ceiling_limit(site.x, site.z, radius);
    let top = site.y.min(limit - 14.0);
    let bottom = top - super::count(levels - 1) * spacing;
    let span = top - bottom + 14.0;
    let hall = Hall::new(
        [site.x, site.z],
        bottom,
        between(seed, 102, 40.0, 60.0),
        span.max(25.0),
        HallVariant::Plain,
        sub(seed, 103),
    );
    let galleries = Galleries::new(
        [site.x, site.z],
        radius,
        [bottom, spacing],
        levels,
        sub(seed, 104),
    );
    let approach = approach([site.x, site.z], 12.0, top, probe, seed)?;
    Some(vec![
        Part::Passage(approach),
        Part::Hall(hall),
        Part::Galleries(galleries),
    ])
}

/// A walk-in mouth: a wide arch in a slope narrowing into a passage that leads down to a
/// chamber.
fn mouth(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let g = probe.at(site.x, site.z);
    let depth = between(seed, 110, 25.0, 55.0);
    let floor = (g.height - depth).min(probe.ceiling_limit(site.x, site.z, 20.0) - 20.0);
    let chamber = Hall::new(
        [site.x, site.z],
        floor,
        between(seed, 111, 26.0, 44.0),
        between(seed, 112, 14.0, 22.0),
        HallVariant::Plain,
        sub(seed, 113),
    );
    let mut approach = approach([site.x, site.z], 8.0, floor + 1.0, probe, seed)?;
    // The mouth itself is the gateway: wider and taller than an approach's.
    let width = between(seed, 114, 4.0, 15.0);
    let mut points = approach.points().to_vec();
    let n = points.len();
    for (i, p) in points.iter_mut().enumerate() {
        let t = super::count(i) / super::count(n - 1);
        p[3] = p[3].max(width * t * t);
        p[4] = p[4].max((width * 1.1 + 4.0) * t * t);
    }
    approach = Passage::new(points, sub(seed, 115));
    Some(vec![Part::Passage(approach), Part::Hall(chamber)])
}

/// A sinkhole: a funnel from dry, level enough ground into a chamber below.
fn sinkhole(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let radius = site.size / 2.0;
    let g = probe.at(site.x, site.z);
    let ring: Vec<Ground> = (0..8)
        .map(|k| {
            let a = TAU * super::count(k) / 8.0;
            probe.at(site.x + radius * a.cos(), site.z + radius * a.sin())
        })
        .collect();
    let low = ring.iter().map(|r| r.height).fold(g.height, f64::min);
    let high = ring.iter().map(|r| r.height).fold(g.height, f64::max);
    if !g.dry() || !ring.iter().all(Ground::dry) || high - low > 0.6 * radius {
        return None;
    }
    let depth = (radius / 1.25).min(between(seed, 120, 15.0, 40.0));
    let bottom = low - depth;
    let funnel = Funnel::new([site.x, site.z], [bottom, low], radius, sub(seed, 121));
    // The chamber lies beside the funnel, under whole rock, so the funnel keeps its walkable
    // slopes; a low passage leads from the funnel's bottom into it.
    let a = TAU * unit(seed, 122);
    let size = between(seed, 124, 34.0, 56.0);
    let off = radius + size * between(seed, 123, 0.3, 0.45);
    let centre = [site.x + off * a.cos(), site.z + off * a.sin()];
    let floor = bottom - between(seed, 127, 2.0, 5.0);
    let ground = probe.at(centre[0], centre[1]).height.min(low);
    let height = between(seed, 125, 12.0, 20.0).min(ground - SINKHOLE_ROOF - floor);
    if height < 8.0 {
        return None;
    }
    let chamber = Hall::new(
        centre,
        floor,
        size,
        height,
        HallVariant::Plain,
        sub(seed, 126),
    );
    let link = Passage::new(
        (0..=3)
            .map(|i| {
                let t = super::count(i) / 3.0;
                let r = t * (off - 0.3 * size);
                [
                    site.x + r * a.cos(),
                    bottom + t * (floor - bottom),
                    site.z + r * a.sin(),
                    between(sub(seed, 128 + i as u64), 1, 3.0, 4.5),
                    between(sub(seed, 132 + i as u64), 1, 6.0, 8.0),
                ]
            })
            .collect(),
        sub(seed, 136),
    );
    Some(vec![
        Part::Funnel(funnel),
        Part::Passage(link),
        Part::Hall(chamber),
    ])
}

/// A sea cave: a passage from the sea into a coastal cliff at sea level, its floor rising to a
/// beach inside; through a narrow headland it comes out at the sea again (an arch).
fn sea_cave(site: &Site, probe: &Probe<'_>) -> Option<Vec<Part>> {
    let seed = site.seed;
    let sea = probe.sea;
    let first = TAU * unit(seed, 130);
    for k in 0..DIRECTIONS {
        let angle = first + TAU * super::count(k) / super::count(DIRECTIONS);
        let (c, s) = (angle.cos(), angle.sin());
        // From the site outwards to the sea: the coast must stand as a cliff.
        let mut r = 0.0;
        let mut coast = None;
        while r < 64.0 {
            let g = probe.at(site.x + r * c, site.z + r * s);
            if g.height < sea - 1.0 && (g.water - sea).abs() < 0.5 {
                coast = Some(r);
                break;
            }
            r += 4.0;
        }
        let Some(coast) = coast else { continue };
        let inland = |d: f64| probe.at(site.x + (coast - d) * c, site.z + (coast - d) * s);
        if inland(10.0).height < sea + 12.0 {
            continue;
        }
        let length = between(seed, 131, 30.0, 80.0).min(site.size);
        // Inland as long as the rock leaves room for a roof; out at the sea again through a
        // narrow headland (an arch).
        let mut end = 8.0;
        let mut through = false;
        while end < length {
            let g = inland(end + 4.0);
            if g.height < sea - 1.0 {
                through = end > 16.0;
                end += 12.0;
                break;
            }
            if g.height < sea + 12.0 {
                break;
            }
            end += 4.0;
        }
        if end < 20.0 {
            continue;
        }
        let half = between(seed, 132, 3.5, 7.0);
        let tall = between(seed, 133, 8.0, 14.0);
        let at = |d: f64, floor: f64, w: f64| -> Waypoint {
            [
                site.x + (coast - d) * c,
                floor,
                site.z + (coast - d) * s,
                w,
                tall,
            ]
        };
        let back = if through { sea - 3.0 } else { sea + 1.0 };
        let points = vec![
            at(-10.0, sea - 4.0, half * 1.3),
            at(end * 0.5, sea - 2.0, half),
            at(end, back, half * 0.8),
        ];
        return Some(vec![Part::Passage(Passage::new(points, sub(seed, 134)))]);
    }
    None
}

/// The steepest grade of the abyss's ledge.
const ABYSS_GRADE: f64 = 0.36;
/// The least height of the abyss's shaft above its lake hall's floor.
const ABYSS_DEPTH: f64 = 60.0;

/// The abyss at `site` with the floor of its lake hall at `floor`: its shape, the hall at its
/// foot and the column where its ledge reaches that hall's floor; `None` where the ground
/// leaves no dry, level enough rim or too little depth.
pub(crate) fn build_abyss(
    site: &Site,
    model: &dyn WorldModel,
    floor: f64,
) -> Option<(Shape, Hall, [f64; 2])> {
    let probe = Probe {
        model,
        sea: f64::from(model.sea_level()),
    };
    let seed = site.seed;
    let radius = (site.size / 2.0).max(14.0);
    // A sinkhole at the top on dry, level enough ground, well away from water.
    let rim_radius = radius * 1.35 + 6.0;
    let g = probe.at(site.x, site.z);
    let ring: Vec<Ground> = (0..DIRECTIONS)
        .flat_map(|k| {
            let a = TAU * super::count(k) / super::count(DIRECTIONS);
            [0.7, 1.0, 1.25].map(|f| {
                let r = rim_radius * f;
                probe.at(site.x + r * a.cos(), site.z + r * a.sin())
            })
        })
        .collect();
    let low = ring.iter().map(|r| r.height).fold(g.height, f64::min);
    let high = ring.iter().map(|r| r.height).fold(g.height, f64::max);
    if !g.dry() || !ring.iter().all(Ground::dry) || high - low > 0.7 * rim_radius {
        return None;
    }
    let funnel_depth = rim_radius / 1.25 * between(seed, 200, 0.6, 0.8);
    let funnel_bottom = low - funnel_depth;
    let top = funnel_bottom + funnel_depth * (radius / rim_radius).powf(1.25);
    let hall_height = between(seed, 201, 24.0, 32.0);
    if top - floor < ABYSS_DEPTH + hall_height {
        return None;
    }
    let ledge = between(seed, 202, 4.5, 7.0);
    let phase = TAU * unit(seed, 203);
    let mut shaft = Abyss::new(
        [site.x, site.z],
        [floor, top],
        radius,
        (ledge, ABYSS_GRADE, phase),
        sub(seed, 204),
    );
    let bridges = 1 + whole(between(seed, 205, 0.0, 2.99));
    for k in 0..bridges {
        let s = sub(seed, 206 + k as u64);
        let y = between(s, 1, floor + hall_height + 14.0, top - 14.0);
        shaft.add_bridge(y, TAU * unit(s, 2), sub(s, 3));
    }
    let hall = Hall::new(
        shaft.centre(floor),
        floor,
        2.0 * radius * between(seed, 210, 1.4, 1.7),
        hall_height,
        HallVariant::Plain,
        sub(seed, 211),
    );
    let mut parts = vec![
        Part::Funnel(Funnel::new(
            [site.x, site.z],
            [funnel_bottom, low],
            rim_radius,
            sub(seed, 212),
        )),
        Part::Hall(hall.clone()),
    ];
    // Side caves open from the ledge at every level.
    let mut y = top - between(seed, 213, 16.0, 28.0);
    let mut k = 0_u64;
    while y > floor + hall_height + 8.0 {
        let s = sub(seed, 300 + k);
        k += 1;
        if unit(s, 1) < 0.8
            && let Some([passage, chamber]) = side_cave(&shaft, y, &probe, s)
        {
            parts.push(passage);
            parts.push(chamber);
        }
        y -= between(s, 2, 22.0, 40.0);
    }
    let [cx, cz] = shaft.centre(floor);
    let out = shaft.radius_at(floor) - shaft.ledge() / 2.0;
    let foot = [cx + out * phase.cos(), cz + out * phase.sin()];
    parts.insert(1, Part::Abyss(shaft));
    let openings = openings(&parts, &probe);
    Some((Shape::new(parts, openings), hall, foot))
}

/// A side cave opening from the abyss's ledge at `y`: a passage into the wall and a chamber at
/// its end, where the rock above holds them.
fn side_cave(shaft: &Abyss, y: f64, probe: &Probe<'_>, seed: u64) -> Option<[Part; 2]> {
    let angle = shaft.turn_at(y);
    let r = shaft.radius_at(y);
    let [cx, cz] = shaft.centre(y);
    let length = between(seed, 3, 14.0, 34.0);
    let bend = between(seed, 4, -0.5, 0.5);
    let size = between(seed, 5, 16.0, 28.0);
    let tall = between(seed, 6, 6.0, 9.0);
    let height = between(seed, 7, 9.0, 13.0);
    let at = |out: f64, turn: f64| {
        let a = angle + turn;
        [cx + out * a.cos(), cz + out * a.sin()]
    };
    let end_y = y + between(seed, 8, -5.0, 5.0);
    let mid = at(r + length * 0.5, bend * 0.5);
    let end = at(r + length, bend);
    let centre = at(r + length + size * 0.35, bend);
    for [x, z] in [mid, end, centre] {
        let g = probe.at(x, z);
        if end_y + height.max(tall) + 4.0 > g.ceiling_limit() {
            return None;
        }
    }
    let start = at(r - shaft.ledge() * 0.6, 0.0);
    let half = between(seed, 9, 2.5, 4.0);
    let passage = Passage::new(
        vec![
            [start[0], y, start[1], half, tall],
            [mid[0], f64::midpoint(y, end_y), mid[1], half * 0.9, tall],
            [end[0], end_y, end[1], half, tall],
        ],
        sub(seed, 10),
    );
    let chamber = Hall::new(
        centre,
        end_y,
        size,
        height,
        HallVariant::Plain,
        sub(seed, 11),
    );
    Some([Part::Passage(passage), Part::Hall(chamber)])
}

/// The smaller angle between two directions.
fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// The block holding coordinate `v`, clamped into the world.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to the world's coordinates, far inside i32"
)]
pub(super) fn block(v: f64) -> i32 {
    v.floor().clamp(-3.0e7, 3.0e7) as i32
}
