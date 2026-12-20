//! Great halls (C1): a ragged dome 60–160 blocks across and 25–70 high, its floor of rubble
//! mounds, basins and terraces rising into the walls, its ceiling hung with spires. Variants:
//! standing columns, a natural bridge crossing at mid-height, a floor stepping down in terraces
//! to a basin.

use std::f64::consts::{PI, TAU};

use soulgen_noise::Lobes;

use super::{Box3, between, count, noise1, noise2, noise3, smoothstep, sub, turn, unit, whole};

/// How far the outline swings in and out, a share of the radius.
const OUTLINE: f64 = 0.18;
/// How far the hall's space is pushed around by noise, a share of its smaller radius.
const WARP: f64 = 0.16;
/// How far the floor rises into the walls, a share of the height.
const RISE: f64 = 0.32;
/// The deepest the hanging spires reach down, a share of the height.
const SPIRES: f64 = 0.2;
/// The most columns a hall has.
const COLUMNS: usize = 9;
/// The highest a terrace steps, in blocks: a fall from it does no harm.
pub(super) const TERRACE_STEP: f64 = 6.0;
/// The lowest hall a bridge crosses, in blocks: a bridge is about 10 thick and needs head room
/// above and room below.
pub(crate) const BRIDGE_HEIGHT: f64 = 38.0;

/// What sets a hall apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HallVariant {
    /// A dome with a rubble floor.
    Plain,
    /// 3–9 floor-to-ceiling columns, waisted, never evenly spaced.
    Columns,
    /// A natural stone bridge crossing at mid-height.
    Bridge,
    /// A floor stepping down in 3–4 terraces to a basin.
    Terraced,
}

/// A column standing from the floor to the ceiling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Column {
    x: f64,
    z: f64,
    /// Radius at mid-height before the waist and flare.
    radius: f64,
    lobes: Lobes,
    seed: u64,
}

/// A natural bridge: a band of rock from wall to wall, arching up a little, bowed sideways.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bridge {
    from: [f64; 2],
    to: [f64; 2],
    /// Y of its axis at the ends.
    y: f64,
    /// How much its axis rises towards the middle.
    rise: f64,
    /// How far it bows sideways in the middle.
    bow: f64,
    half_thick: f64,
    half_width: f64,
    seed: u64,
}

impl Bridge {
    /// A bridge from `from` to `to` (ends deep in the walls) with its axis at `y`, its arch,
    /// bow and thickness drawn from `seed`.
    pub(super) fn span(from: [f64; 2], to: [f64; 2], y: f64, seed: u64) -> Self {
        let half = (to[0] - from[0]).hypot(to[1] - from[1]) / 2.0;
        Self {
            from,
            to,
            y,
            rise: between(seed, 1, 2.0, 7.0),
            bow: between(seed, 2, -0.12, 0.12) * half,
            half_thick: between(seed, 3, 4.5, 6.0),
            half_width: between(seed, 4, 3.0, 5.0),
            seed: sub(seed, 5),
        }
    }

    /// The depth of the hall's air the bridge leaves at `pos`: negative inside the bridge,
    /// `f64::INFINITY` beyond its ends.
    pub(super) fn depth(&self, pos: [f64; 3]) -> f64 {
        let [x, y, z] = pos;
        let (ex, ez) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        let len2 = ex * ex + ez * ez;
        let (px, pz) = (x - self.from[0], z - self.from[1]);
        let t = (px * ex + pz * ez) / len2;
        if !(0.0..=1.0).contains(&t) {
            return f64::INFINITY;
        }
        let len = len2.sqrt();
        let arc = (PI * t).sin();
        let lateral = (pz * ex - px * ez) / len - self.bow * arc;
        let along = t * len;
        let axis = self.y + self.rise * arc + 1.5 * noise3(self.seed, pos, 7.0);
        let w = self.half_width * (1.0 + 0.3 * noise1(sub(self.seed, 1), along, 23.0));
        let th = self.half_thick * (1.0 + 0.2 * noise1(sub(self.seed, 2), along, 31.0));
        let (l, v) = ((lateral / w).abs(), ((y - axis) / th).abs());
        let q = (l * l * l + v * v * v).cbrt();
        (q - 1.0) * w.min(th)
    }
}

/// A great hall.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hall {
    centre: [f64; 2],
    /// Y of the floor's middle level.
    floor: f64,
    /// Half its length and width.
    radii: [f64; 2],
    /// Cosine and sine of its orientation.
    turn: (f64, f64),
    height: f64,
    variant: HallVariant,
    /// Terraces of the floor, 0 for none, and their step in blocks.
    terraces: (usize, f64),
    lobes: Lobes,
    columns: Vec<Column>,
    bridge: Option<Bridge>,
    seed: u64,
}

impl Hall {
    /// A hall `size` blocks long and `height` high with its floor's middle at `floor`, drawn
    /// from `seed`. A bridge needs [`BRIDGE_HEIGHT`]: a lower hall gets columns instead.
    pub(crate) fn new(
        centre: [f64; 2],
        floor: f64,
        size: f64,
        height: f64,
        variant: HallVariant,
        seed: u64,
    ) -> Self {
        let a = size / 2.0;
        let b = a * between(seed, 1, 0.6, 0.95);
        let angle = TAU * unit(seed, 2);
        let variant = match variant {
            HallVariant::Bridge if height < BRIDGE_HEIGHT => HallVariant::Columns,
            v => v,
        };
        let mut hall = Self {
            centre,
            floor,
            radii: [a, b],
            turn: (angle.cos(), angle.sin()),
            height,
            variant,
            terraces: (0, 0.0),
            lobes: Lobes::new(sub(seed, 3), 2, 6),
            columns: Vec::new(),
            bridge: None,
            seed,
        };
        match variant {
            HallVariant::Plain => {}
            HallVariant::Columns => hall.place_columns(),
            HallVariant::Bridge => {
                hall.place_bridge();
                // A few columns stand in the larger bridge halls.
                if unit(seed, 4) < 0.4 {
                    hall.place_columns();
                    hall.columns.truncate(3);
                }
            }
            HallVariant::Terraced => {
                let levels = 3 + whole(between(seed, 5, 0.0, 2.0));
                hall.terraces = (levels, between(seed, 6, 3.5, TERRACE_STEP));
            }
        }
        hall
    }

    /// The variant it was built as.
    #[cfg(test)]
    pub(crate) fn variant(&self) -> HallVariant {
        self.variant
    }

    /// The number of its columns.
    #[cfg(test)]
    pub(crate) fn column_count(&self) -> usize {
        self.columns.len()
    }

    /// Whether a bridge crosses it.
    #[cfg(test)]
    pub(crate) fn has_bridge(&self) -> bool {
        self.bridge.is_some()
    }

    /// Y of the floor's middle level.
    pub(crate) fn floor(&self) -> f64 {
        self.floor
    }

    /// Its centre's column.
    pub(crate) fn centre(&self) -> [f64; 2] {
        self.centre
    }

    /// Half its length and width.
    pub(crate) fn radii(&self) -> [f64; 2] {
        self.radii
    }

    /// The point of the column `(x, z)` in the hall's own frame, warped: `(u, v)` along its
    /// length and width, and how far out it lies (1 at the rim).
    fn frame(&self, pos: [f64; 3]) -> (f64, f64, f64) {
        let [a, b] = self.radii;
        let warp = WARP * b.min(90.0);
        let dx = pos[0] - self.centre[0] + warp * noise3(sub(self.seed, 7), pos, 47.0);
        let dz = pos[2] - self.centre[1] + warp * noise3(sub(self.seed, 8), pos, 47.0);
        let (u, v) = turn(dx, dz, self.turn);
        let rho = (u / a).hypot(v / b) / (1.0 + OUTLINE * self.lobes.towards(u / a, v / b));
        (u, v, rho)
    }

    /// Y of the floor at `(x, z)`, `u` along the hall, `rho` out from its middle.
    fn floor_at(&self, x: f64, z: f64, u: f64, rho: f64) -> f64 {
        let rubble = 3.0 * noise2(sub(self.seed, 9), x, z, 23.0)
            + 1.5 * noise2(sub(self.seed, 10), x, z, 9.0);
        let rise = RISE * self.height * rho * rho * rho;
        let (levels, step) = self.terraces;
        if levels == 0 {
            return self.floor + rubble + rise;
        }
        // Terraces climb along the hall from a basin at one end; their edges wander.
        let t = (u / self.radii[0] + 0.15 * noise2(sub(self.seed, 11), x, z, 31.0) + 1.0) / 2.0;
        let level = (t * count(levels)).floor().clamp(0.0, count(levels - 1));
        // The lowest terrace sinks gently into a basin towards the hall's end.
        let basin = -4.0 * smoothstep(0.0, 0.5, 1.0 - t * count(levels));
        let middle = count(levels - 1) / 2.0;
        self.floor + (level - middle) * step + basin + 0.5 * rubble + rise
    }

    /// Y of the ceiling at `pos`, `rho` out from the hall's middle.
    fn ceiling_at(&self, pos: [f64; 3], rho: f64) -> f64 {
        let h = self.height;
        let dome = (1.0 - rho * rho).max(0.0).powf(0.45);
        let rough = 0.1 * h * noise3(sub(self.seed, 12), pos, 27.0);
        let spire = (1.7 * noise2(sub(self.seed, 13), pos[0], pos[2], 11.0)).clamp(0.0, 1.0);
        self.floor + h * dome + rough - SPIRES * h * spire * spire
    }

    /// A box holding its air.
    pub(crate) fn bounds(&self) -> Box3 {
        let [a, b] = self.radii;
        let reach = a * (1.0 + OUTLINE) + WARP * b.min(90.0) + 2.0;
        let (levels, step) = self.terraces;
        let low = count(levels) * step / 2.0 + 8.0;
        Box3::around(
            self.centre,
            reach,
            self.floor - low,
            self.floor + 1.15 * self.height + 4.0,
        )
    }

    /// The depth at `pos`.
    pub(crate) fn depth(&self, pos: [f64; 3]) -> f64 {
        let (u, _, rho) = self.frame(pos);
        let floor = self.floor_at(pos[0], pos[2], u, rho);
        let ceiling = self.ceiling_at(pos, rho);
        let y = pos[1];
        (y - floor)
            .min(ceiling - y)
            .min((1.0 - rho) * self.radii[1] + 6.0)
            .min(-self.kept(pos))
    }

    /// How deep `pos` lies inside the rock the hall keeps standing in its air (columns, the
    /// bridge): positive inside.
    pub(crate) fn kept(&self, pos: [f64; 3]) -> f64 {
        let y = pos[1];
        let mut kept = super::ROCK;
        for c in &self.columns {
            let (dx, dz) = (pos[0] - c.x, pos[2] - c.z);
            let t = ((y - self.floor) / self.height).clamp(0.0, 1.0) * 2.0 - 1.0;
            let radius = c.radius * (0.72 + 0.55 * t * t) * (1.0 + 0.22 * c.lobes.towards(dx, dz))
                + 1.2 * noise3(c.seed, pos, 9.0);
            kept = kept.max(radius - dx.hypot(dz));
        }
        if let Some(bridge) = &self.bridge {
            kept = kept.max(-bridge.depth(pos));
        }
        kept
    }

    /// The floor and ceiling at column `(x, z)`, where the hall is open there.
    pub(crate) fn span(&self, x: f64, z: f64) -> Option<(f64, f64)> {
        let pos = [x, self.floor + self.height / 2.0, z];
        let (u, _, rho) = self.frame(pos);
        if rho >= 1.0 {
            return None;
        }
        let floor = self.floor_at(x, z, u, rho);
        let ceiling = self.ceiling_at(pos, rho);
        (ceiling > floor + 3.0).then_some((floor, ceiling))
    }

    /// Places 3–9 columns of random thickness at random spacing inside the inner hall.
    fn place_columns(&mut self) {
        let [a, b] = self.radii;
        let want = 3 + whole(between(self.seed, 20, 0.0, 6.99));
        let mut tries = 0;
        while self.columns.len() < want.min(COLUMNS) && tries < 60 {
            tries += 1;
            let s = sub(self.seed, 100 + tries);
            let angle = TAU * unit(s, 1);
            let rho = 0.75 * unit(s, 2).sqrt();
            // Thin columns are common, massive ones rare.
            let radius = 2.0 + 5.5 * unit(s, 3) * unit(s, 4);
            let (u, v) = (rho * a * angle.cos(), rho * b * angle.sin());
            let (c, sn) = self.turn;
            let (x, z) = (
                self.centre[0] + u * c - v * sn,
                self.centre[1] + u * sn + v * c,
            );
            let gap = between(s, 5, 6.0, 24.0);
            let free = self
                .columns
                .iter()
                .all(|o| (o.x - x).hypot(o.z - z) > o.radius + radius + gap);
            if free {
                self.columns.push(Column {
                    x,
                    z,
                    radius,
                    lobes: Lobes::new(sub(s, 6), 2, 5),
                    seed: sub(s, 7),
                });
            }
        }
    }

    /// Places a bridge across the hall at mid-height, its ends deep in the walls.
    fn place_bridge(&mut self) {
        let s = sub(self.seed, 30);
        let [a, b] = self.radii;
        // Across the hall's width more often than along it: a shorter, bolder span.
        let angle = PI / 2.0 + between(s, 1, -0.9, 0.9);
        let (dc, ds) = (angle.cos(), angle.sin());
        let half = 1.35 * (a * dc).hypot(b * ds);
        let off = between(s, 2, -0.25, 0.25) * b;
        let (c, sn) = self.turn;
        let (mu, mv) = (-ds * off, dc * off);
        let end = |k: f64| {
            let (u, v) = (mu + k * half * dc, mv + k * half * ds);
            [
                self.centre[0] + u * c - v * sn,
                self.centre[1] + u * sn + v * c,
            ]
        };
        self.bridge = Some(Bridge {
            from: end(-1.0),
            to: end(1.0),
            y: self.floor + self.height * between(s, 3, 0.36, 0.5),
            rise: between(s, 4, 2.0, 7.0),
            bow: between(s, 5, -0.15, 0.15) * half,
            half_thick: between(s, 6, 4.5, 6.0),
            half_width: between(s, 7, 3.0, 5.5),
            seed: sub(s, 8),
        });
    }
}
