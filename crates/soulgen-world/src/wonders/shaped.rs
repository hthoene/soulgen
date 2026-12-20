//! Shaped wonders: the highlights the world model shapes into the ground itself, volcanoes,
//! cenotes and sea karst (`docs/design/fantasy-nature.md`, T5, T7, T20).
//!
//! They stand on candidates of the highlight grid like every other wonder and are drawn the
//! same way ([`super::Siting`] takes theirs as its own and draws its other kinds only for the
//! rest), but they are sited from the ground before any wonder shaped it ([`Field::Ground`],
//! rivers and lakes included), so the model can ask for them while it computes a column's
//! height without asking for itself. Volcanoes raise a cone with a crater on dry land of the
//! mountains, the rivers at its foot cutting through its flanks; cenotes cut a round shaft with
//! a pool held by its own walls; sea karst raises towers out of shallow warm bays.
//!
//! What they look like in blocks (lava in the crater, mossy shaft walls, green tower tops) is
//! [`super::ShapedBlocks`]; volcano materials of the slopes are the surface's.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use soulgen_core::cache::Cache;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{Bounds, Lake, WonderGround, WonderTier};
use soulgen_core::seed::WorldSeed;
use soulgen_core::wonder_grid::{Candidate, WonderGrid};
use soulgen_noise::Cells;
use soulgen_noise::hash::{self, mix64};
use soulgen_noise::outline::{Lobes, wave};

use super::{
    ACCEPT, CLIMATE, HIGHLIGHT_CACHE, Member, NEIGHBOURS, PICK, RING, SITE_SPACING, SPOT, SPOTS,
    TRIES, Wonder, WondersConfig, ground_at, members, offset, parity,
};
use crate::fantasy::FantasyConfig;

/// What a sample for siting asks: the ground before the wonders, its water and climate.
const BEFORE: FieldSet = FieldSet::of(&[
    Field::Ground,
    Field::WaterLevel,
    Field::River,
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
    Field::Landform,
]);
/// Most shapes reaching one area at once; more are left out (they never come so close).
pub const NEARBY: usize = 6;
/// How far a volcano's outline swings in and out, as a share of its radius.
const OUTLINE_SWING: f64 = 0.1;
/// How far a cenote's opening swings in and out, as a share of its radius.
const OPENING_SWING: f64 = 0.12;
/// How far the foot of a tower of sea karst swings in and out, as a share of its radius.
const TOWER_SWING: f64 = 0.25;
/// Highest a tower of sea karst rises above the sea, as a multiple of its radius.
const TOWER_ASPECT: f64 = 4.0;
/// Highest a volcano's rim stands below the highest ground, blocks.
const TOP_HEADROOM: f32 = 12.0;
/// Lowest and highest cone of a volcano above its foot, blocks.
const CONE_BLOCKS: (f64, f64) = (40.0, 140.0);
/// Blocks from a cenote's opening its pool's level holds, so the lattice keeps it flat.
const POOL_MARGIN: f64 = 5.0;
/// Blocks beyond a crater's rim its lake's level holds.
const CRATER_MARGIN: f64 = 2.0;
/// Salts of the shapes' draws.
const OUTLINE: u64 = 0x0071;
const RIM: u64 = 0x0072;
const GULLIES: u64 = 0x0073;
const FLOWS: u64 = 0x0074;
const LAVA: u64 = 0x0075;
const DEPTH: u64 = 0x0076;

/// Ids of the worlds' shaped wonders, so a thread's last chunk is never taken for another's.
static IDS: AtomicU64 = AtomicU64::new(0);

/// The shapes of one chunk of one world's shaped wonders: their id, the chunk, its shapes.
type Last = Option<(u64, (i32, i32), Nearby)>;

thread_local! {
    /// The shapes of the chunk asked for last on this thread: the model samples a chunk's
    /// columns one by one.
    static LAST: Cell<Last> = const { Cell::new(None) };
}

/// How the model shapes a kind into the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shaping {
    /// A cone with a crater ([`Volcano`]).
    Volcano,
    /// A shaft with a pool ([`Cenote`]).
    Cenote,
    /// Towers in a bay ([`SeaKarst`]).
    SeaKarst,
}

/// A volcano: a cone on dry land, a crater at its top holding lava or a lake.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volcano {
    /// Blocks from the centre to the foot.
    pub radius: f32,
    /// Blocks from the centre to the crater's rim.
    pub crater: f32,
    /// Y of the ground at the centre before the cone.
    pub base: f32,
    /// Y of the crater's rim.
    pub top: f32,
    /// Y of the crater's floor.
    pub floor: f32,
    /// Y of the lava's or the lake's surface in the crater.
    pub level: f32,
    /// Whether the crater holds lava (else water).
    pub lava: bool,
}

/// A cenote: a round shaft with steep walls and a pool held by them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cenote {
    /// Blocks from the centre to the walls.
    pub radius: f32,
    /// Y of the pool's surface.
    pub level: f32,
    /// Y of the pool's floor.
    pub floor: f32,
}

/// Sea karst: steep towers standing in a shallow bay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeaKarst {
    /// Blocks from the centre to the bay's last towers.
    pub radius: f32,
    /// Blocks between neighbouring towers.
    pub spacing: f32,
    /// Height of the tallest towers above the sea, blocks.
    pub height: f32,
}

/// The form of a shaped wonder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// A volcano.
    Volcano(Volcano),
    /// A cenote.
    Cenote(Cenote),
    /// Sea karst.
    SeaKarst(SeaKarst),
}

/// One shaped wonder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Its kind ([`Wonder::kind`]).
    pub kind: u16,
    /// Block X of its centre.
    pub x: i32,
    /// Block Z of its centre.
    pub z: i32,
    /// Its size, blocks.
    pub size: i32,
    /// The radius of its footprint ([`Wonder::radius`]): the ground trees and rocks keep off.
    pub footprint: i32,
    /// The farthest it changes the ground from its centre, blocks.
    pub reach: f32,
    /// Everything random about it comes from here.
    pub seed: u64,
    /// Its form.
    pub form: Form,
}

/// What a column of a volcano is: for the surface's materials and vents.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolcanoColumn {
    /// Blocks from the centre.
    pub dist: f32,
    /// [`Self::dist`] as a share of the radius: 0 at the centre, 1 at the foot.
    pub rr: f32,
    /// Whether the column lies inside the crater's rim.
    pub crater: bool,
    /// How much it lies in one of the radial streaks of old lava rock down the upper slopes,
    /// `0..=1`.
    pub flow: f32,
}

impl Shape {
    /// The wonder it is.
    pub fn wonder(&self) -> Wonder {
        Wonder {
            kind: self.kind,
            x: self.x,
            z: self.z,
            size: self.size,
            radius: self.footprint,
            seed: self.seed,
        }
    }

    /// The volcano, if it is one.
    pub fn volcano(&self) -> Option<&Volcano> {
        match &self.form {
            Form::Volcano(v) => Some(v),
            Form::Cenote(_) | Form::SeaKarst(_) => None,
        }
    }

    /// Whether it changes the ground in the blocks `x0..=x1` by `z0..=z1`.
    pub fn reaches(&self, [x0, z0, x1, z1]: [i32; 4]) -> bool {
        let dx = f64::from((x0 - self.x).max(self.x - x1).max(0));
        let dz = f64::from((z0 - self.z).max(self.z - z1).max(0));
        dx.hypot(dz) <= f64::from(self.reach)
    }

    /// Distance and direction (radians) of `(x, z)` from the centre.
    fn polar(&self, x: i32, z: i32) -> (f64, f64) {
        let (dx, dz) = (f64::from(x - self.x), f64::from(z - self.z));
        (dx.hypot(dz), dz.atan2(dx))
    }

    /// The column at `(x, z)` of the volcano, `None` beyond its foot or if it is none.
    pub fn volcano_column(&self, x: i32, z: i32) -> Option<VolcanoColumn> {
        let v = self.volcano()?;
        let (d, angle) = self.polar(x, z);
        let outline =
            f64::from(v.radius) * (1.0 + OUTLINE_SWING * wave(self.seed ^ OUTLINE, angle, 2, 5));
        if d >= outline {
            return None;
        }
        let rim = self.rim(v, angle);
        let t = ((d - rim) / (outline - rim)).clamp(0.0, 1.0);
        let streak = smoothstep(0.45, 0.8, wave(self.seed ^ FLOWS, angle, 5, 11));
        let flow = if d <= rim {
            0.0
        } else {
            streak * (1.0 - smoothstep(0.45, 0.85, t))
        };
        Some(VolcanoColumn {
            dist: crate::to_f32(d),
            rr: crate::to_f32(d / outline),
            crater: d <= rim,
            flow: crate::to_f32(flow),
        })
    }

    /// Distance of `(x, z)` from the centre of cenote `c` and its opening's edge there.
    pub fn cenote_edge(&self, c: &Cenote, x: i32, z: i32) -> (f64, f64) {
        let (d, angle) = self.polar(x, z);
        let edge =
            f64::from(c.radius) * (1.0 + OPENING_SWING * wave(self.seed ^ OUTLINE, angle, 2, 5));
        (d, edge)
    }

    /// The crater's rim radius of volcano `v` towards `angle`.
    fn rim(&self, v: &Volcano, angle: f64) -> f64 {
        f64::from(v.crater) * (1.0 + 0.08 * wave(self.seed ^ RIM, angle, 3, 6))
    }

    /// Shapes `column` at `(x, z)`, sampled before the wonders, into the ground with this
    /// wonder: raises a cone (`raise`) or cuts and fills a crater, shaft or bay (`!raise`), so
    /// every raise comes before any cut.
    #[expect(clippy::too_many_arguments, reason = "one column and what lies there")]
    fn shape(&self, x: i32, z: i32, column: &mut ColumnSample, sea: f32, raise: bool, site: f32) {
        match &self.form {
            Form::Volcano(v) => self.volcano_shape(v, x, z, column, raise, site),
            Form::Cenote(c) if !raise => self.cenote_shape(c, x, z, column),
            Form::SeaKarst(k) if raise => self.karst_shape(k, x, z, column, sea),
            Form::Cenote(_) | Form::SeaKarst(_) => {}
        }
    }

    /// The cone of `v` at `(x, z)`, or its crater; the cone keeps off the water of rivers and
    /// lakes and the building ground of structures (`site`, as [`Field::Site`]) at its foot.
    #[expect(clippy::too_many_arguments, reason = "one column and what lies there")]
    fn volcano_shape(
        &self,
        v: &Volcano,
        x: i32,
        z: i32,
        column: &mut ColumnSample,
        raise: bool,
        site: f32,
    ) {
        let (d, angle) = self.polar(x, z);
        let outline =
            f64::from(v.radius) * (1.0 + OUTLINE_SWING * wave(self.seed ^ OUTLINE, angle, 2, 5));
        if d >= outline {
            return;
        }
        let rim = self.rim(v, angle);
        let (top, floor, base) = (f64::from(v.top), f64::from(v.floor), f64::from(v.base));
        if !raise {
            if d <= rim + CRATER_MARGIN && !v.lava {
                column.water_level = v.level;
                column.river = 0.0;
            }
            if d < rim {
                let bowl = floor + (top - floor) * smoothstep(0.45, 1.0, d / rim);
                column.height = column.height.min(crate::to_f32(bowl));
            }
            return;
        }
        let ground = f64::from(column.height);
        let cone = if d <= rim {
            top
        } else {
            let t = (d - rim) / (outline - rim);
            let gullies =
                1.0 + 0.22 * wave(self.seed ^ GULLIES, angle, 9, 17) * smoothstep(0.05, 0.5, t);
            let s = smoothstep(0.35, 1.0, t);
            let foot = base + (ground - base) * s;
            let cone = foot + (top - base) * (1.0 - t).powf(1.7) * gullies;
            cone + (ground.max(cone) - cone) * s
        };
        // Water stays as the rivers and lakes have it: a river at the foot cuts through the
        // flank, its banks rise with the cone only away from the channel.
        if column.water_level > column.height - 1.0 {
            return;
        }
        let keep = (1.0 - f64::from(column.river.clamp(0.0, 1.0)))
            * (1.0 - f64::from(site.clamp(0.0, 1.0)));
        let raised = ground + (cone - ground) * keep * keep;
        column.height = crate::to_f32(raised);
    }

    fn cenote_shape(&self, c: &Cenote, x: i32, z: i32, column: &mut ColumnSample) {
        let (d, edge) = self.cenote_edge(c, x, z);
        if d >= edge + POOL_MARGIN {
            return;
        }
        column.water_level = c.level;
        column.river = 0.0;
        if d < edge {
            let q = d / edge;
            let floor = f64::from(c.floor) - 2.0 * (1.0 - q * q);
            column.height = column.height.min(crate::to_f32(floor));
        }
    }

    fn karst_shape(&self, k: &SeaKarst, x: i32, z: i32, column: &mut ColumnSample, sea: f32) {
        if column.river > 0.0 || column.water_level > sea + 0.5 || column.height >= sea - 0.5 {
            return;
        }
        let (d, _) = self.polar(x, z);
        let fall = 1.0 - smoothstep(0.55, 1.0, d / f64::from(k.radius));
        if fall <= 0.0 {
            return;
        }
        let spacing = f64::from(k.spacing);
        let cell =
            Cells::new(self.seed, 0.6).sample2(f64::from(x) / spacing, f64::from(z) / spacing);
        let (present, size, tall) = (
            hash::unit(cell.id),
            hash::unit(cell.id.rotate_left(21)),
            hash::unit(cell.id.rotate_left(42)),
        );
        if present >= 0.6 {
            return;
        }
        // Each tower's foot has its own lobes and dents, never a turned circle.
        let base = 0.25 + 0.12 * size;
        if cell.f1 >= base * (1.0 + TOWER_SWING) {
            return;
        }
        let lobes = Lobes::new(cell.id.rotate_left(7), 2, 4);
        let (px, pz) = (f64::from(x) / spacing, f64::from(z) / spacing);
        let radius =
            base * (1.0 + TOWER_SWING * lobes.towards(px - cell.point.0, pz - cell.point.1));
        let wall = 1.0 - smoothstep(radius * 0.78, radius, cell.f1);
        if wall <= 0.0 {
            return;
        }
        let from_centre = (cell.f1 / radius).min(1.0);
        let dome = 1.0 - 0.3 * from_centre * from_centre;
        // Stout towers, not needles: no taller than a few times as wide.
        let tallest = f64::from(k.height).min(TOWER_ASPECT * base * spacing);
        let rise = tallest * (0.4 + 0.6 * tall) * fall * dome;
        if rise < 4.0 {
            return;
        }
        let ground = f64::from(column.height);
        let top = f64::from(sea) + rise;
        column.height = crate::to_f32(ground + (top - ground) * wall);
    }
}

impl Shape {
    /// The lake it holds: a crater lake or a cenote's pool; `None` for lava and sea karst.
    pub fn lake(&self) -> Option<Lake> {
        let (radius, level) = match &self.form {
            Form::Volcano(v) if !v.lava => (f64::from(v.crater) * 1.1 + CRATER_MARGIN, v.level),
            Form::Cenote(c) => (
                f64::from(c.radius) * (1.0 + OPENING_SWING) + POOL_MARGIN,
                c.level,
            ),
            Form::Volcano(_) | Form::SeaKarst(_) => return None,
        };
        let (x, z) = (f64::from(self.x), f64::from(self.z));
        Some(Lake {
            bounds: Bounds {
                x0: x - radius,
                z0: z - radius,
                x1: x + radius,
                z1: z + radius,
            },
            level,
            area_blocks: crate::to_f32(std::f64::consts::PI * radius * radius),
        })
    }
}

/// The shapes reaching one area, at most [`NEARBY`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Nearby {
    shapes: [Option<Shape>; NEARBY],
}

impl Nearby {
    /// No shapes.
    pub const EMPTY: Self = Self {
        shapes: [None; NEARBY],
    };

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.shapes.iter().all(Option::is_none)
    }

    /// The shapes.
    pub fn iter(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().flatten()
    }

    fn push(&mut self, shape: Shape) {
        if let Some(slot) = self.shapes.iter_mut().find(|s| s.is_none()) {
            *slot = Some(shape);
        }
    }

    /// Shapes `column` at `(x, z)`, sampled before the wonders, with every shape: first the
    /// raises, then the cuts. `site` is how much the column belongs to a structure's building
    /// ground ([`Field::Site`]): no cone rises there.
    pub fn shape(&self, x: i32, z: i32, column: &mut ColumnSample, sea: f32, site: f32) {
        for raise in [true, false] {
            for s in self.iter() {
                s.shape(x, z, column, sea, raise, site);
            }
        }
    }
}

/// The shaped wonders of a world: a pure function of the seed, the configuration and the world
/// model's ground before them.
#[derive(Debug)]
pub struct ShapedWonders {
    id: u64,
    grid: WonderGrid,
    /// Every kind of the highlight tier, shaped or not: the draw of a candidate's kind is the
    /// same as [`super::Siting`]'s.
    members: Vec<Member>,
    max_height: f32,
    structure_clearance: i32,
    lava: f64,
    shift: i32,
    /// How far a shape may reach from its cell's candidate.
    reach: i32,
    cache: Cache<(i32, i32), [Option<Shape>; 3]>,
}

impl ShapedWonders {
    /// The shaped wonders of `config` with the fantasy dial `fantasy`, drawn from `seed`, below
    /// the highest ground `max_height`; `None` where none can stand.
    pub fn new(
        config: &WondersConfig,
        fantasy: &FantasyConfig,
        seed: WorldSeed,
        max_height: i32,
    ) -> Option<Self> {
        let members: Vec<Member> = members(config, fantasy)
            .into_iter()
            .filter(|m| m.kind.tier() == WonderTier::Highlight)
            .collect();
        let largest = members
            .iter()
            .filter(|m| m.shape.is_some())
            .map(|m| m.sizes.1)
            .max()?;
        let grid = config.highlight.grid(seed.derive("wonders.highlight"))?;
        let t = grid.tier();
        let spill = if t.cluster > 0.0 { t.cluster_reach } else { 0 };
        let shift = t.cell / 4;
        Some(Self {
            id: IDS.fetch_add(1, Ordering::Relaxed),
            members,
            max_height: crate::as_f32(max_height),
            structure_clearance: config.structure_clearance_blocks,
            lava: config.volcano_lava,
            shift,
            // A volcano's outline swings out a tenth beyond half its size; the rest less.
            reach: largest * 6 / 10 + 8 + shift + spill,
            cache: Cache::new(HIGHLIGHT_CACHE),
            grid,
        })
    }

    /// The shapes reaching into chunk `(cx, cz)`.
    pub fn chunk(&self, model: &dyn WorldModel, (cx, cz): (i32, i32)) -> Nearby {
        if let Some((id, at, nearby)) = LAST.get()
            && id == self.id
            && at == (cx, cz)
        {
            return nearby;
        }
        let mut nearby = Nearby::EMPTY;
        let (x0, z0) = (cx << 4, cz << 4);
        self.near(model, [x0, z0, x0 + 15, z0 + 15], &mut nearby);
        LAST.set(Some((self.id, (cx, cz), nearby)));
        nearby
    }

    /// Adds the shapes reaching into the blocks `x0..=x1` by `z0..=z1` to `out`.
    pub fn near(&self, model: &dyn WorldModel, area: [i32; 4], out: &mut Nearby) {
        self.each(model, area, |s| out.push(*s));
    }

    /// Calls `f` with every shape reaching into the blocks `x0..=x1` by `z0..=z1`.
    pub fn each(&self, model: &dyn WorldModel, area: [i32; 4], mut f: impl FnMut(&Shape)) {
        let [x0, z0, x1, z1] = area;
        let cell = self.grid.tier().cell;
        let cells = |a: i32, b: i32| {
            a.saturating_sub(self.reach).div_euclid(cell)
                ..=b.saturating_add(self.reach).div_euclid(cell)
        };
        let xs = cells(x0, x1);
        for cz in cells(z0, z1) {
            for cx in xs.clone() {
                for s in self.cell(model, cx, cz).iter().flatten() {
                    if s.reaches(area) {
                        f(s);
                    }
                }
            }
        }
    }

    /// The shapes of cell `(cx, cz)` of the highlight grid, by their candidates' order.
    pub fn cell(
        &self,
        model: &dyn WorldModel,
        cx: i32,
        cz: i32,
    ) -> std::sync::Arc<[Option<Shape>; 3]> {
        self.cache
            .get_or_compute((cx, cz), || self.site_cell(model, cx, cz))
    }

    /// Sites the candidates of cell `(cx, cz)`: none of a kind its neighbours of a lower
    /// parity class or its earlier candidates already have.
    fn site_cell(&self, model: &dyn WorldModel, cx: i32, cz: i32) -> [Option<Shape>; 3] {
        let mut out = [None; 3];
        let mut candidates = Vec::with_capacity(3);
        self.grid.cell(cx, cz, &mut candidates);
        let mut own = Vec::new();
        let mut neighbours: Option<Vec<u16>> = None;
        for c in &candidates {
            let Some(slot) = out.get_mut(usize::from(c.member)) else {
                continue;
            };
            *slot = self.site(model, c, &mut |kind| {
                own.contains(&kind)
                    || neighbours
                        .get_or_insert_with(|| self.neighbour_kinds(model, (cx, cz)))
                        .contains(&kind)
            });
            if let Some(s) = slot {
                own.push(s.kind);
            }
        }
        out
    }

    /// The kinds of the shapes of the neighbours of cell `(cx, cz)` of a lower parity class.
    fn neighbour_kinds(&self, model: &dyn WorldModel, (cx, cz): (i32, i32)) -> Vec<u16> {
        let class = parity(cx, cz);
        let mut kinds = Vec::new();
        for (dx, dz) in NEIGHBOURS {
            let (nx, nz) = (cx + dx, cz + dz);
            if parity(nx, nz) < class {
                kinds.extend(self.cell(model, nx, nz).iter().flatten().map(|s| s.kind));
            }
        }
        kinds
    }

    /// The shape at candidate `c`, if the kind drawn for it is a shaped one and fits: the draw
    /// of [`super::Siting::site`] on the ground before the wonders. A kind for which `taken`
    /// holds is passed over; a drawn kind that is not shaped ends the search (the siting of
    /// the other kinds takes the candidate). A shaped kind that finds no room at the candidate
    /// tries the spots nearby before the next kind is drawn.
    fn site(
        &self,
        model: &dyn WorldModel,
        c: &Candidate,
        taken: &mut dyn FnMut(u16) -> bool,
    ) -> Option<Shape> {
        let sea = crate::as_f32(model.sea_level());
        let mut sample = [ColumnSample::default()];
        model.sample(&[[c.x, c.z]], CLIMATE, &mut sample);
        let landform = model.landform_name(sample[0].landform);
        let most: f64 = self
            .members
            .iter()
            .map(|m| m.kind.weight(&sample[0], landform).clamp(0.0, 1.0) * m.factor)
            .sum();
        let accept = hash::unit(mix64(c.seed ^ ACCEPT));
        if accept >= most.min(1.0) {
            return None;
        }
        let centre = before(model, c.x, c.z);
        let mut chances = self.chances(&centre, model, sea);
        let total: f64 = chances.iter().sum();
        if accept >= total.min(1.0) {
            return None;
        }
        for attempt in 0..TRIES {
            let left: f64 = chances.iter().sum();
            if left <= 0.0 {
                break;
            }
            let mut pick = hash::unit(mix64(c.seed ^ PICK ^ attempt)) * left;
            let mut chosen = None;
            for (i, chance) in chances.iter().enumerate() {
                if *chance <= 0.0 {
                    continue;
                }
                chosen = Some(i);
                if pick < *chance {
                    break;
                }
                pick -= *chance;
            }
            let i = chosen?;
            if let Some(chance) = chances.get_mut(i) {
                *chance = 0.0;
            }
            let member = self.members.get(i)?;
            // A kind that is not shaped: the siting of the others takes the candidate.
            let shaping = member.shape?;
            if taken(member.index) {
                continue;
            }
            for spot in 0..SPOTS {
                let (x, z, column) = if spot == 0 {
                    (c.x, c.z, centre)
                } else {
                    let draw = |salt: u64| 2.0 * hash::unit(mix64(c.seed ^ SPOT ^ salt)) - 1.0;
                    let shift = f64::from(self.shift);
                    let (x, z) = (
                        offset(c.x, draw(spot) * shift),
                        offset(c.z, draw(spot << 8) * shift),
                    );
                    let column = before(model, x, z);
                    let fits = self
                        .chances(&column, model, sea)
                        .get(i)
                        .is_some_and(|&c| c > 0.0);
                    if !fits {
                        continue;
                    }
                    (x, z, column)
                };
                if let Some(s) = self.fit(model, member, shaping, c, x, z, &column) {
                    return Some(s);
                }
            }
        }
        None
    }

    /// The chance of each member at `column`: its weight there where its ground is.
    fn chances(
        &self,
        column: &ColumnSample,
        model: &dyn WorldModel,
        sea: f32,
    ) -> [f64; super::kinds::REGISTRY.len()] {
        let landform = model.landform_name(column.landform);
        let here = ground_at(column, sea);
        let mut chances = [0.0_f64; super::kinds::REGISTRY.len()];
        for (chance, member) in chances.iter_mut().zip(&self.members) {
            let ground = match member.kind.ground() {
                WonderGround::Lake => WonderGround::Land,
                other => other,
            };
            if here == Some(ground) {
                *chance = member.kind.weight(column, landform).clamp(0.0, 1.0) * member.factor;
            }
        }
        chances
    }

    /// The shape of `member` for candidate `c` at `(x, z)` (whose column before the wonders is
    /// `centre`), if it finds its ground there; the drawn size first, then the smallest.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one candidate's spot"
    )]
    fn fit(
        &self,
        model: &dyn WorldModel,
        member: &Member,
        shaping: Shaping,
        c: &Candidate,
        x: i32,
        z: i32,
        centre: &ColumnSample,
    ) -> Option<Shape> {
        let (low, high) = member.sizes;
        let span = f64::from(high - low);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a share of a size range in i32"
        )]
        let drawn = low + ((span + 1.0) * c.size).floor().min(span) as i32;
        let seed = mix64(c.seed ^ u64::from(member.index));
        let at = Spot {
            model,
            x,
            z,
            sea: crate::as_f32(model.sea_level()),
            centre,
        };
        [drawn, low]
            .into_iter()
            .take(if drawn > low { 2 } else { 1 })
            .find_map(|size| {
                let form = match shaping {
                    Shaping::Volcano => self.volcano(&at, size, seed),
                    Shaping::Cenote => cenote(&at, size, seed),
                    Shaping::SeaKarst => sea_karst(&at, size, seed),
                }?;
                let (reach, footprint, clear) = form_reach(&form, size);
                if self.near_structure(model, x, z, clear) {
                    return None;
                }
                Some(Shape {
                    kind: member.index,
                    x,
                    z,
                    size,
                    footprint,
                    reach: crate::to_f32(reach),
                    seed,
                    form,
                })
            })
    }

    /// A volcano of `size` at `at`, if the land there is dry, the upper cone free of water and
    /// the rim below the highest ground.
    fn volcano(&self, at: &Spot<'_>, size: i32, seed: u64) -> Option<Form> {
        let radius = f64::from(size) / 2.0;
        let base = at.centre.ground;
        let jitter = hash::unit(mix64(seed ^ DEPTH));
        let height = (0.3 * f64::from(size) * (0.85 + 0.3 * jitter))
            .clamp(CONE_BLOCKS.0, CONE_BLOCKS.1)
            .min(f64::from(self.max_height - TOP_HEADROOM - base));
        if height < CONE_BLOCKS.0 {
            return None;
        }
        // The upper cone dry: no river or lake where the crater and upper slopes stand.
        let upper = at.grid(radius * 0.55, 16.0);
        if !upper.iter().all(|s| s.river <= 0.0 && dry(s)) {
            return None;
        }
        // The cone stands out: the ground halfway down is not far above its foot.
        if upper
            .iter()
            .any(|s| f64::from(s.ground - base) > 0.45 * height)
        {
            return None;
        }
        let foot = at.ring(radius);
        if foot
            .iter()
            .filter(|s| dry(s) && s.ground > at.sea + 2.0)
            .count()
            < 7
        {
            return None;
        }
        let crater = (radius * (0.16 + 0.06 * hash::unit(mix64(seed ^ RIM)))).max(14.0);
        let depth = (0.25 * height).clamp(12.0, 30.0);
        let top = f64::from(base) + height;
        let floor = top - depth;
        Some(Form::Volcano(Volcano {
            radius: crate::to_f32(radius),
            crater: crate::to_f32(crater),
            base,
            top: crate::to_f32(top),
            floor: crate::to_f32(floor),
            level: crate::to_f32((floor + 0.45 * depth).floor()),
            lava: hash::unit(mix64(seed ^ LAVA)) < self.lava,
        }))
    }

    /// Whether the building ground of a structure lies within the structure clearance of
    /// `reach` blocks around `(x, z)`.
    fn near_structure(&self, model: &dyn WorldModel, x: i32, z: i32, reach: f64) -> bool {
        #[expect(clippy::cast_possible_truncation, reason = "a shape's reach, blocks")]
        let reach = reach.ceil() as i32 + self.structure_clearance;
        let steps = reach / SITE_SPACING;
        let mut positions = Vec::new();
        for j in -steps..=steps {
            for i in -steps..=steps {
                let (dx, dz) = (i * SITE_SPACING, j * SITE_SPACING);
                if dx * dx + dz * dz <= reach * reach {
                    positions.push([x + dx, z + dz]);
                }
            }
        }
        let mut out = vec![ColumnSample::default(); positions.len()];
        model.sample(&positions, FieldSet::of(&[Field::Site]), &mut out);
        out.iter().any(|s| s.site > 0.0)
    }
}

/// The column at `(x, z)` before the wonders, its ground as its height.
fn before(model: &dyn WorldModel, x: i32, z: i32) -> ColumnSample {
    let mut sample = [ColumnSample::default()];
    model.sample(&[[x, z]], BEFORE, &mut sample);
    let [mut column] = sample;
    column.height = column.ground;
    column
}

/// A candidate's spot being tried.
struct Spot<'a> {
    model: &'a dyn WorldModel,
    x: i32,
    z: i32,
    sea: f32,
    centre: &'a ColumnSample,
}

impl Spot<'_> {
    /// The columns before the wonders at 8 points `radius` blocks around.
    fn ring(&self, radius: f64) -> [ColumnSample; 8] {
        let positions = RING.map(|(dx, dz)| {
            [
                offset(self.x, f64::from(dx) * radius / 10.0),
                offset(self.z, f64::from(dz) * radius / 10.0),
            ]
        });
        let mut out = [ColumnSample::default(); 8];
        self.model.sample(&positions, BEFORE, &mut out);
        out
    }

    /// The columns before the wonders `step` blocks apart within `radius` blocks.
    fn grid(&self, radius: f64, step: f64) -> Vec<ColumnSample> {
        #[expect(clippy::cast_possible_truncation, reason = "a shape's radius in steps")]
        let n = (radius / step).ceil() as i32;
        let mut positions = Vec::new();
        for j in -n..=n {
            for i in -n..=n {
                let (dx, dz) = (f64::from(i) * step, f64::from(j) * step);
                if dx.hypot(dz) <= radius {
                    positions.push([offset(self.x, dx), offset(self.z, dz)]);
                }
            }
        }
        let mut out = vec![ColumnSample::default(); positions.len()];
        self.model.sample(&positions, BEFORE, &mut out);
        out
    }
}

/// Whether a column before the wonders lies dry.
fn dry(s: &ColumnSample) -> bool {
    s.water_level <= s.ground - 1.0
}

/// A cenote of `size` at `at`, if the ground around is dry, out of rivers, level enough for
/// its walls to hold a pool (a gentle slope gives one wall more height) and high enough above
/// the sea.
fn cenote(at: &Spot<'_>, size: i32, seed: u64) -> Option<Form> {
    let radius = f64::from(size) / 2.0;
    let outer = radius * (1.0 + OPENING_SWING);
    if !at
        .grid(outer + 5.0, 6.0)
        .iter()
        .all(|s| s.river <= 0.0 && dry(s))
    {
        return None;
    }
    let mut rim = [ColumnSample::default(); 16];
    let (near, far) = rim.split_at_mut(8);
    near.copy_from_slice(&at.ring(outer + 2.0));
    far.copy_from_slice(&at.ring(outer + 6.0));
    let low = rim.iter().map(|s| s.ground).fold(f32::INFINITY, f32::min);
    let high = rim
        .iter()
        .map(|s| s.ground)
        .fold(f32::NEG_INFINITY, f32::max);
    if f64::from(high - low) > 1.25 * radius.max(16.0) {
        return None;
    }
    let draw = hash::unit(mix64(seed ^ DEPTH));
    let pool = 5.0 + (5.0 * draw).floor();
    let drop = 8.0 + 14.0 * hash::unit(mix64(seed ^ RIM));
    let lowest = f64::from(at.sea) + 2.0 + pool;
    let level = (f64::from(low) - drop).floor().max(lowest);
    if f64::from(low) - level < 5.0 {
        return None;
    }
    Some(Form::Cenote(Cenote {
        radius: crate::to_f32(radius),
        level: crate::to_f32(level),
        floor: crate::to_f32(level - pool),
    }))
}

/// Sea karst of `size` at `at`, if the bay is shallow, with land around and no deep water.
fn sea_karst(at: &Spot<'_>, size: i32, seed: u64) -> Option<Form> {
    let radius = f64::from(size) / 2.0;
    let depth = at.sea - at.centre.ground;
    if !(2.0..=16.0).contains(&depth) {
        return None;
    }
    // Land within the bay, no deep water in its heart (ocean monuments stand in deep ocean).
    let (outer, inner) = (at.ring(radius), at.ring(radius / 2.0));
    let land = outer
        .iter()
        .chain(&inner)
        .chain(&at.ring(radius * 1.6))
        .any(|s| s.ground > at.sea + 1.0);
    let deep = inner.iter().any(|s| s.ground < at.sea - 28.0)
        || outer.iter().any(|s| s.ground < at.sea - 40.0);
    if !land || deep {
        return None;
    }
    Some(Form::SeaKarst(SeaKarst {
        radius: crate::to_f32(radius),
        spacing: crate::to_f32(22.0 + 12.0 * hash::unit(mix64(seed ^ RIM))),
        height: crate::to_f32(18.0 + 22.0 * hash::unit(mix64(seed ^ DEPTH))),
    }))
}

/// How far `form` of `size` changes the ground, the radius of its footprint and how far from
/// its centre the ground is kept clear of structures (beyond, a volcano's foot rises around
/// their building ground).
fn form_reach(form: &Form, size: i32) -> (f64, i32, f64) {
    let half = f64::from(size) / 2.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a footprint of a shape, blocks"
    )]
    match form {
        Form::Volcano(_) => {
            // The whole cone: its surface is painted, trees root only where soil stays.
            let outline = half * (1.0 + OUTLINE_SWING) + 1.0;
            (outline, outline.ceil() as i32, 0.55 * half)
        }
        Form::Cenote(_) => {
            let outer = half * (1.0 + OPENING_SWING);
            let reach = outer + POOL_MARGIN + 1.0;
            (reach, (outer + 1.0).ceil() as i32, reach)
        }
        Form::SeaKarst(_) => (half, half.ceil() as i32, half),
    }
}

/// 0 below `edge0`, 1 above `edge1`, smooth between.
fn smoothstep(edge0: f64, edge1: f64, v: f64) -> f64 {
    let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
