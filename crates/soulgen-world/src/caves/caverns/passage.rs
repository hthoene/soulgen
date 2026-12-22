//! Passages: walk-in mouths (C6), the approaches leading from a cavern up to them, mountain
//! hall windows (C5) and sea caves (C8). A passage follows a line of points, each with its floor
//! Y, half width and height; its cross-section is an arch over a floor that never drops more
//! steeply than its points do.

use super::{Box3, noise2, noise3, sub};

/// One point of a passage's line: X, floor Y, Z, half width and height.
pub(crate) type Waypoint = [f64; 5];

/// How far the passage's space is pushed around by noise, in blocks.
const WARP: f64 = 2.5;

/// The narrowest a passage gets: half its width and its height, in blocks. The host samples it
/// every 4 blocks across and 8 up; between two samples less would pinch shut.
const NARROWEST: (f64, f64) = (4.5, 11.0);

/// How thick the rock under a passage's floor is on average, in blocks: at least one of the
/// host's samples every 8 blocks lies well inside it.
const BED: f64 = 13.0;
/// How much thicker or thinner the bed gets along the passage, in blocks.
const BED_UNEVEN: f64 = 3.0;
/// How far the bed reaches beyond the passage's sides, in blocks.
const BED_SIDE: f64 = 2.0;

/// A passage.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Passage {
    points: Vec<Waypoint>,
    seed: u64,
}

impl Passage {
    /// A passage along `points`, drawn from `seed`; nowhere narrower than [`NARROWEST`].
    pub(crate) fn new(mut points: Vec<Waypoint>, seed: u64) -> Self {
        for p in &mut points {
            p[3] = p[3].max(NARROWEST.0);
            p[4] = p[4].max(NARROWEST.1);
        }
        Self { points, seed }
    }

    /// Its points.
    pub(crate) fn points(&self) -> &[Waypoint] {
        &self.points
    }

    /// The steepest grade of its floor between two points.
    #[cfg(test)]
    pub(crate) fn steepest(&self) -> f64 {
        self.points
            .windows(2)
            .map(|w| {
                let run = (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]).max(1e-6);
                (w[1][1] - w[0][1]).abs() / run
            })
            .fold(0.0, f64::max)
    }

    /// A box holding its air and the bed under it.
    pub(crate) fn bounds(&self) -> Box3 {
        let mut b = Self::around(&self.points);
        b.min[1] -= BED + BED_UNEVEN;
        b
    }

    /// Boxes holding the air of each stretch between two points.
    pub(crate) fn pieces(&self) -> impl Iterator<Item = Box3> + '_ {
        self.points.windows(2).map(Self::around)
    }

    /// A box holding the air along `points`.
    fn around(points: &[Waypoint]) -> Box3 {
        let mut b = Box3 {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            let reach = p[3] + WARP + 1.0;
            b.min[0] = b.min[0].min(p[0] - reach);
            b.max[0] = b.max[0].max(p[0] + reach);
            b.min[2] = b.min[2].min(p[2] - reach);
            b.max[2] = b.max[2].max(p[2] + reach);
            b.min[1] = b.min[1].min(p[1] - 4.0);
            b.max[1] = b.max[1].max(p[1] + p[4] + WARP + 2.0);
        }
        b
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        self.deepest(pos, |lateral, floor, half, height| {
            let q = (lateral / half).min(1.0);
            let ceiling = floor + height * (1.0 - q * q * q * q).sqrt();
            (half - lateral).min(y - floor).min(ceiling - y)
        })
    }

    /// How deep `pos` lies in the bed of rock under its floor, whose underside hangs lowest
    /// under the middle: other caves below never cut the way.
    pub(crate) fn bed(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        let uneven = BED_UNEVEN * noise2(sub(self.seed, 4), pos[0], pos[2], 19.0);
        self.deepest(pos, |lateral, floor, half, _| {
            let side = half + BED_SIDE;
            let q = (lateral / side).min(1.0);
            let underside = floor - (BED + uneven) * (1.0 - 0.6 * q * q);
            (side - lateral).min(floor - y).min(y - underside)
        })
    }

    /// The highest value of `section` at `pos` over the passage's stretches, given the distance
    /// from their line, their floor's Y, half width and height there.
    #[inline]
    fn deepest(&self, pos: [f64; 3], section: impl Fn(f64, f64, f64, f64) -> f64) -> f64 {
        let x = pos[0] + WARP * noise3(sub(self.seed, 1), pos, 17.0);
        let z = pos[2] + WARP * noise3(sub(self.seed, 2), pos, 17.0);
        let bump = 1.2 * noise2(sub(self.seed, 3), x, z, 7.0);
        let mut best = super::ROCK;
        for w in self.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ex, ez) = (b[0] - a[0], b[2] - a[2]);
            let len2 = (ex * ex + ez * ez).max(1e-9);
            let t = (((x - a[0]) * ex + (z - a[2]) * ez) / len2).clamp(0.0, 1.0);
            let lerp = |i: usize| a[i] + (b[i] - a[i]) * t;
            let lateral = (x - lerp(0)).hypot(z - lerp(2));
            best = best.max(section(lateral, lerp(1) + bump, lerp(3), lerp(4)));
        }
        best
    }
}
