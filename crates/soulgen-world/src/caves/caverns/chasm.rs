//! Chasms (C2): rifts 150–500 blocks long, 8–20 wide and up to 90 deep, ragged and winding,
//! crossed by one to three natural bridges. Their floors climb at both ends to the rim's level
//! at a walkable grade, so a chasm is entered at its ends and its depth is never hidden; along
//! one wall ledges stand at most [`LEDGE_SPACING`] blocks apart. Underground the walls lean
//! together into a roof crack; a gorge opens to the sky.

use super::{Box3, between, noise1, noise3, smoothstep, sub, turn, unit, whole};

/// The steepest grade of the floor's climb at the ends: walkable.
const GRADE: f64 = 0.55;
/// The most blocks of height between two ledges.
pub(crate) const LEDGE_SPACING: f64 = 15.0;
/// How far a ledge stands out from its wall.
const LEDGE: f64 = 4.5;
/// How thick a ledge is below its top.
const LEDGE_THICK: f64 = 8.0;
/// Height of the roof crack above the rim of a chasm underground.
const ROOF: f64 = 12.0;

/// A natural bridge across the chasm.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bridge {
    /// Where along the chasm.
    at: f64,
    /// Y of its axis.
    y: f64,
    half_len: f64,
    half_thick: f64,
}

/// A chasm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chasm {
    start: [f64; 2],
    /// Cosine and sine of its direction.
    turn: (f64, f64),
    length: f64,
    half_width: f64,
    /// Y of the rim.
    top: f64,
    depth: f64,
    /// Whether it opens to the sky (a gorge), and up to which Y its air then reaches.
    sky: Option<f64>,
    /// The side its ledges stand on: `1.0` or `-1.0`.
    ledges: f64,
    bridges: Vec<Bridge>,
    seed: u64,
}

impl Chasm {
    /// A chasm from `start` along `angle` (radians), `length` long, `width` wide and `depth`
    /// deep below its rim at `top`; a gorge open up to `sky` if given.
    pub(crate) fn new(
        start: [f64; 2],
        angle: f64,
        [length, width, depth]: [f64; 3],
        top: f64,
        sky: Option<f64>,
        seed: u64,
    ) -> Self {
        // The floor climbs to the rim at both ends: a short chasm cannot be as deep.
        let depth = depth.min(GRADE * length * 0.45);
        let mut chasm = Self {
            start,
            turn: (angle.cos(), angle.sin()),
            length,
            half_width: width / 2.0,
            top,
            depth,
            sky,
            ledges: if unit(seed, 1) < 0.5 { 1.0 } else { -1.0 },
            bridges: Vec::new(),
            seed,
        };
        let want = 1 + whole(between(seed, 2, 0.0, 2.99));
        for k in 0..want {
            let s = sub(seed, 10 + u64::from(u8::try_from(k).unwrap_or(0)));
            let at = length * (0.2 + 0.6 * (count_f(k) + unit(s, 1)) / count_f(want));
            let floor = chasm.floor_at(at);
            let room = top - floor;
            let half_thick = between(s, 2, 4.5, 6.0);
            let y = top - between(s, 3, 6.0, (0.45 * room).max(7.0));
            if y - half_thick > floor + 8.0 {
                chasm.bridges.push(Bridge {
                    at,
                    y,
                    half_len: between(s, 4, 3.0, 5.0),
                    half_thick,
                });
            }
        }
        chasm
    }

    /// Its length.
    pub(crate) fn length(&self) -> f64 {
        self.length
    }

    /// Its depth below the rim in the middle.
    pub(crate) fn depth_below_rim(&self) -> f64 {
        self.depth
    }

    /// Y of its rim.
    pub(crate) fn top(&self) -> f64 {
        self.top
    }

    /// The number of its bridges.
    pub(crate) fn bridge_count(&self) -> usize {
        self.bridges.len()
    }

    /// The column on its axis at share `which` of its length (`0` its start, `1` its end).
    pub(crate) fn end(&self, which: f64) -> [f64; 2] {
        let s = which * self.length;
        let lateral = self.curve(s);
        let (c, sn) = self.turn;
        [
            self.start[0] + s * c - lateral * sn,
            self.start[1] + s * sn + lateral * c,
        ]
    }

    /// The side-to-side wander of its axis at `s`.
    fn curve(&self, s: f64) -> f64 {
        0.1 * self.length * noise1(sub(self.seed, 3), s, 0.45 * self.length)
            + 5.0 * noise1(sub(self.seed, 4), s, 37.0)
    }

    /// How far `s` lies from the nearer end.
    fn from_end(&self, s: f64) -> f64 {
        s.min(self.length - s)
    }

    /// Y of the floor at `s`: down at a walkable grade from both ends to its depth.
    fn floor_at(&self, s: f64) -> f64 {
        let deep = self.top - self.depth;
        let climb = self.top - GRADE * self.from_end(s);
        deep.max(climb) + 3.0 * noise1(sub(self.seed, 5), s, 19.0)
    }

    /// Half the width at `s` and `y`, before the ledges.
    fn half_width_at(&self, s: f64, y: f64, floor: f64) -> f64 {
        let taper = smoothstep(-6.0, 0.15 * self.length, self.from_end(s));
        let hw = self.half_width
            * (0.8 + 0.3 * noise1(sub(self.seed, 6), s, 60.0))
            * (0.45 + 0.55 * taper);
        if y <= self.top {
            let t = ((y - floor) / (self.top - floor).max(1.0)).clamp(0.0, 1.0);
            return hw * (0.6 + 0.4 * t.sqrt());
        }
        match self.sky {
            Some(_) => hw * (1.0 + (y - self.top) / 18.0),
            None => hw * (1.0 - (y - self.top) / ROOF),
        }
    }

    /// The axis coordinates of `pos`: along the chasm and across it from its axis.
    fn local(&self, pos: [f64; 3]) -> (f64, f64) {
        let (u, v) = turn(pos[0] - self.start[0], pos[2] - self.start[1], self.turn);
        (u, v - self.curve(u) + 2.0 * noise3(sub(self.seed, 7), pos, 13.0))
    }

    /// Whether a ledge stands at `s` and `y` on its side.
    fn ledge(&self, s: f64, y: f64) -> bool {
        if noise1(sub(self.seed, 8), s, 41.0) < -0.6 {
            return false;
        }
        let phase = 4.0 * noise1(sub(self.seed, 9), s, 53.0);
        let q = (self.top - 4.0 - y + phase) / LEDGE_SPACING;
        q > 0.0 && q - q.floor() < LEDGE_THICK / LEDGE_SPACING
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        let reach = 0.1 * self.length + 5.0 + 2.0 + self.half_width * 1.4 + 4.0;
        let top = match self.sky {
            Some(sky) => sky,
            None => self.top + ROOF + 3.0,
        };
        let (c, s) = self.turn;
        let mut b = Box3 {
            min: [f64::INFINITY, self.top - self.depth - 6.0, f64::INFINITY],
            max: [f64::NEG_INFINITY, top, f64::NEG_INFINITY],
        };
        for (u, v) in [
            (-6.0, -reach),
            (-6.0, reach),
            (self.length + 6.0, -reach),
            (self.length + 6.0, reach),
        ] {
            let (x, z) = (self.start[0] + u * c - v * s, self.start[1] + u * s + v * c);
            b.min[0] = b.min[0].min(x);
            b.min[2] = b.min[2].min(z);
            b.max[0] = b.max[0].max(x);
            b.max[2] = b.max[2].max(z);
        }
        b
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let (s, lateral) = self.local(pos);
        if self.from_end(s) < -8.0 {
            return -8.0;
        }
        let y = pos[1];
        let floor = self.floor_at(s);
        let hw = self.half_width_at(s, y, floor);
        (hw - lateral.abs())
            .min(y - floor)
            .min(-self.kept_at(s, lateral, y, hw))
    }

    /// How deep `pos` lies inside the rock the chasm keeps standing (its bridges, its ledges):
    /// positive inside.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        let (s, lateral) = self.local(pos);
        let floor = self.floor_at(s);
        let hw = self.half_width_at(s, pos[1], floor);
        self.kept_at(s, lateral, pos[1], hw)
    }

    /// [`Self::kept`] at `s` along the chasm, `lateral` across it, `y`, where it is `hw` wide.
    fn kept_at(&self, s: f64, lateral: f64, y: f64, hw: f64) -> f64 {
        let mut kept = super::ROCK;
        if lateral * self.ledges > 0.0 && self.ledge(s, y) {
            // From the ledge's edge into the wall a little way, where it holds on.
            kept = (lateral.abs() - (hw - LEDGE)).min(hw + 3.0 - lateral.abs());
        }
        for b in &self.bridges {
            let (l, v) = (
                ((s - b.at) / b.half_len).abs(),
                ((y - b.y) / b.half_thick).abs(),
            );
            let q = (l * l * l + v * v * v).cbrt();
            kept = kept.max((1.0 - q) * b.half_len.min(b.half_thick));
        }
        kept
    }

    /// The floor and the rim at column `(x, z)`, where the chasm is open there.
    pub(crate) fn span(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        let (s, lateral) = self.local([x, self.top, z]);
        let floor = self.floor_at(s);
        (self.from_end(s) > 0.0 && lateral.abs() < self.half_width_at(s, self.top, floor))
            .then_some((floor, self.top))
    }
}

/// A small index as a factor.
fn count_f(k: usize) -> f64 {
    super::count(k)
}
