//! Field maps: pictures of SoulGen's world model (height, water, climate, landforms, wonders,
//! caves)
//! straight from the generator, without a server or a world folder: previews of terrain before
//! any chunk is generated.

use std::path::Path;

use soulgen_core::cave::{CaveTier, Character};
use soulgen_core::field::{ColumnSample, Field, FieldMaps, FieldSet, Grid, WorldModel};
use soulgen_core::role::{Bounds, WaterBodies, WonderTier};
use soulgen_world::caves::{CavePlan, Caves};
use soulgen_world::wonders::Wonders;

use crate::biome;
use crate::canvas::{BACKGROUND, Canvas};
use crate::maps::{contour_band, ramp, share, with_footer, with_legend};
use crate::material::{Rgb, as_f32, mix, scale};
use crate::section::{Cut, WORLD_MAX, WORLD_MIN, line, save_columns};
use crate::table::BiomeTable;
use crate::world::{Area, Id, Registry, Resolver};

/// The maps drawn when `--only` is not given.
const DEFAULT_MAPS: &str = "height,water,temperature,humidity,landform";

/// Distinct colours of landforms, by index.
const LANDFORM_COLORS: [Rgb; 11] = [
    [120, 178, 86],
    [150, 120, 96],
    [214, 186, 92],
    [96, 150, 196],
    [196, 104, 92],
    [168, 120, 196],
    [92, 186, 168],
    [226, 150, 66],
    [140, 140, 140],
    [206, 118, 168],
    [240, 214, 150],
];

/// One picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Map {
    /// Terrain height with relief and contour lines.
    Height,
    /// Water depth and rivers over grey land.
    Water,
    /// The dominant landform, with a legend.
    Landform,
    /// The surface biomes Vanilla's table chooses from the climate, with a legend.
    Biomes,
    /// The river network over the height: reaches by width and order, lakes, waterfalls.
    Rivers,
    /// The wonders over the height: footprints by kind, the wonder grid's candidates.
    Wonders,
    /// The cave plan over the land: provinces by character, caverns by kind, the cave grid's
    /// candidates.
    Caves,
    /// One field on a colour scale.
    Scalar(Field),
}

impl Map {
    fn name(self) -> &'static str {
        match self {
            Self::Height => "height",
            Self::Water => "water",
            Self::Landform => "landform",
            Self::Biomes => "biomes",
            Self::Rivers => "rivers",
            Self::Wonders => "wonders",
            Self::Caves => "caves",
            Self::Scalar(field) => field.name(),
        }
    }

    /// The fields the map is drawn from.
    fn fields(self) -> FieldSet {
        let base = FieldSet::of(&[Field::Height]);
        match self {
            Self::Height => base,
            Self::Water => base.with(Field::WaterLevel).with(Field::River),
            Self::Landform => base.with(Field::Landform),
            Self::Biomes => base.union(FieldSet::of(&BIOME_INPUTS)),
            Self::Rivers | Self::Wonders | Self::Caves => base.with(Field::WaterLevel),
            Self::Scalar(field) => base.with(field),
        }
    }
}

/// The climate fields in the order Vanilla's biome table takes them.
pub(crate) const BIOME_INPUTS: [Field; 5] = [
    Field::Temperature,
    Field::Humidity,
    Field::Continentalness,
    Field::Erosion,
    Field::Ridges,
];

/// The maps named in `only` (comma-separated: `height`, `water`, `landform`, `biomes`,
/// `rivers`, `wonders`, `caves`, `climate` or any field name), the default set if `None`.
pub(crate) fn parse_maps(only: Option<&str>) -> Result<Vec<Map>, String> {
    let mut maps = Vec::new();
    for name in only.unwrap_or(DEFAULT_MAPS).split(',').map(str::trim) {
        let add = match name {
            "height" => vec![Map::Height],
            "water" => vec![Map::Water],
            "landform" => vec![Map::Landform],
            "biomes" => vec![Map::Biomes],
            "rivers" => vec![Map::Rivers],
            "wonders" => vec![Map::Wonders],
            "caves" => vec![Map::Caves],
            "climate" => vec![
                Map::Scalar(Field::Temperature),
                Map::Scalar(Field::Humidity),
                Map::Scalar(Field::Continentalness),
                Map::Scalar(Field::Erosion),
                Map::Scalar(Field::Ridges),
            ],
            other => {
                let field = Field::from_name(other).ok_or_else(|| {
                    let fields: Vec<&str> = Field::ALL.iter().map(|f| f.name()).collect();
                    format!(
                        "unknown field map {other} (height, water, landform, biomes, rivers, wonders, caves, climate, {})",
                        fields.join(", ")
                    )
                })?;
                vec![Map::Scalar(field)]
            }
        };
        for map in add {
            if !maps.contains(&map) {
                maps.push(map);
            }
        }
    }
    Ok(maps)
}

/// What to draw.
#[derive(Debug)]
pub(crate) struct Request<'a> {
    pub(crate) area: Area,
    pub(crate) blocks_per_pixel: u32,
    pub(crate) maps: &'a [Map],
    pub(crate) threads: usize,
    /// Written under the pictures.
    pub(crate) caption: String,
    /// Vanilla's biome table, for the biome map.
    pub(crate) table: Option<&'a BiomeTable>,
    /// The world's wonders, for the wonder map.
    pub(crate) wonders: Option<&'a Wonders>,
    /// The world's cave plan, for the cave map.
    pub(crate) caves: Option<&'a Caves>,
}

/// Samples the fields of `request` from `model` and writes one PNG per map into `out_dir`.
pub(crate) fn render(
    model: &dyn WorldModel,
    request: &Request<'_>,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let s = request.blocks_per_pixel.max(1);
    let half = i32::try_from(s / 2)?;
    let grid = Grid {
        x0: request.area.x0 + half,
        z0: request.area.z0 + half,
        width: request.area.width.div_ceil(s) as usize,
        depth: request.area.depth.div_ceil(s) as usize,
        step: i32::try_from(s)?,
    };
    let fields = request
        .maps
        .iter()
        .fold(FieldSet::EMPTY, |set, map| set.union(map.fields()));
    let fields = FieldMaps::sample(model, grid, fields, request.threads);
    std::fs::create_dir_all(out_dir)?;
    for map in request.maps {
        let picture = match map {
            Map::Height => height(&fields),
            Map::Water => water(&fields, model.sea_level()),
            Map::Landform => landform(&fields, model),
            Map::Biomes => biomes(
                &fields,
                request.table.ok_or("the biome map needs --vanilla DIR")?,
            ),
            Map::Rivers => rivers(&fields, model, request),
            Map::Wonders => wonders(
                &fields,
                request,
                request
                    .wonders
                    .ok_or("the wonder map needs the world's wonders")?,
            ),
            Map::Caves => caves(
                &fields,
                request,
                request
                    .caves
                    .ok_or("the cave map needs the world's cave plan")?,
            ),
            Map::Scalar(field) => scalar(&fields, *field),
        };
        with_footer(&picture, &request.caption)
            .save(&out_dir.join(format!("{}.png", map.name())))?;
    }
    Ok(())
}

/// Blocks of the field cross-section, resolved once.
struct Blocks {
    air: Id,
    water: Id,
    grass: Id,
    dirt: Id,
    stone: Id,
    snow: Id,
    sand: Id,
    gravel: Id,
    red_sand: Id,
    deepslate: Id,
    bedrock: Id,
    /// Badlands bands, by height.
    bands: [Id; 6],
}

impl Blocks {
    fn new(resolver: &mut Resolver<'_>) -> Self {
        let mut block = |name: &str| resolver.block(name, "minecraft:plains");
        Self {
            air: block("minecraft:air"),
            water: block("minecraft:water"),
            grass: block("minecraft:grass_block"),
            dirt: block("minecraft:dirt"),
            stone: block("minecraft:stone"),
            snow: block("minecraft:snow_block"),
            sand: block("minecraft:sand"),
            gravel: block("minecraft:gravel"),
            red_sand: block("minecraft:red_sand"),
            deepslate: block("minecraft:deepslate"),
            bedrock: block("minecraft:bedrock"),
            bands: [
                "terracotta",
                "orange_terracotta",
                "terracotta",
                "yellow_terracotta",
                "white_terracotta",
                "red_terracotta",
            ]
            .map(|name| block(&format!("minecraft:{name}"))),
        }
    }
}

/// Lowest ground y covered with snow in the field cross-section.
const SNOW_LINE: i32 = 200;
/// Height difference between neighbouring columns (blocks) above which the ground is bare rock.
const STEEP: f32 = 3.0;

/// Draws a vertical cut along `cut` through the ground and water of the world model to `out`:
/// stone, soil and water from the fields, the surface chosen from the landform and slope (badlands
/// bands for mesas and canyons, snow on high peaks). A preview of shapes, not of surface rules.
pub(crate) fn section(
    model: &dyn WorldModel,
    cut: Cut,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let points = line(cut.from, cut.to);
    let positions: Vec<[i32; 2]> = points.iter().map(|&(x, z)| [x, z]).collect();
    let mut samples = vec![ColumnSample::default(); positions.len()];
    let fields = FieldSet::of(&[Field::Height, Field::WaterLevel, Field::Landform]);
    model.sample(&positions, fields, &mut samples);
    let registry = Registry::default();
    let blocks = Blocks::new(&mut Resolver::new(&registry));
    let columns: Vec<Option<Vec<Id>>> = (0..samples.len())
        .map(|i| {
            let before = samples[i.saturating_sub(1)].height;
            let after = samples.get(i + 1).map_or(before, |s| s.height);
            let steep = (after - before).abs() > 2.0 * STEEP;
            Some(field_column(model, &samples[i], steep, &blocks))
        })
        .collect();
    save_columns(&columns, &registry.materials(), cut, out)
}

/// The blocks of one column of the field cross-section, from the top of the world down.
fn field_column(model: &dyn WorldModel, sample: &ColumnSample, steep: bool, b: &Blocks) -> Vec<Id> {
    let ground = to_block(sample.height);
    let water = to_block(sample.water_level);
    let badlands = matches!(
        model.landform_name(sample.landform),
        Some("mesas" | "canyons")
    );
    let band = |y: i32| b.bands[usize::try_from((y / 3).rem_euclid(6)).unwrap_or(0)];
    (WORLD_MIN..=WORLD_MAX)
        .rev()
        .map(|y| {
            let depth = ground - y;
            match depth {
                d if d < 0 => {
                    if y < water {
                        b.water
                    } else {
                        b.air
                    }
                }
                _ if y == WORLD_MIN => b.bedrock,
                _ if y < 0 => b.deepslate,
                0 if ground < water => {
                    if water - ground > 8 {
                        b.gravel
                    } else {
                        b.sand
                    }
                }
                0 if ground >= SNOW_LINE => b.snow,
                _ if badlands && depth < 40 => {
                    if depth == 0 && !steep {
                        b.red_sand
                    } else {
                        band(y)
                    }
                }
                _ if steep && depth < 4 => b.stone,
                0 => b.grass,
                1..=3 => b.dirt,
                _ => b.stone,
            }
        })
        .collect()
}

/// The block y of a field height (the surface lies in the block below it).
#[expect(
    clippy::cast_possible_truncation,
    reason = "heights stay within the world's y range"
)]
fn to_block(height: f32) -> i32 {
    height.floor().clamp(-1e6, 1e6) as i32
}

/// Brightness from the slope of the ground at pixel `(i, j)` (light from the north-west).
fn relief(fields: &FieldMaps, i: usize, j: usize) -> f32 {
    let grid = fields.grid();
    let h = |i: usize, j: usize| fields.get(Field::Height, i, j);
    let dx = h((i + 1).min(grid.width - 1), j) - h(i.saturating_sub(1), j);
    let dz = h(i, (j + 1).min(grid.depth - 1)) - h(i, j.saturating_sub(1));
    let slope = (dx + dz) / (2.0 * as_f32(grid.step));
    (1.0 + 0.35 * slope).clamp(0.5, 1.45)
}

/// A canvas of the grid's size with `color` per pixel, shaded by the relief by `shading`.
fn draw(fields: &FieldMaps, shading: f32, color: impl Fn(usize, usize) -> Rgb) -> Canvas {
    let grid = fields.grid();
    let mut canvas = Canvas::new(grid.width, grid.depth, BACKGROUND);
    for j in 0..grid.depth {
        for i in 0..grid.width {
            let shade = 1.0 + (relief(fields, i, j) - 1.0) * shading;
            canvas.set(i, j, scale(color(i, j), shade));
        }
    }
    canvas
}

fn height(fields: &FieldMaps) -> Canvas {
    let grid = fields.grid();
    // Contours every `minor` blocks, every fourth one stronger; wider when zoomed out.
    let minor = if grid.step >= 4 { 16.0 } else { 8.0 };
    let band = |i: usize, j: usize| contour_band(fields.get(Field::Height, i, j), minor);
    let map = draw(fields, 0.6, |i, j| {
        let c = ramp(fields.get(Field::Height, i, j));
        let here = band(i, j);
        let next = [(i + 1, j), (i, j + 1)]
            .into_iter()
            .filter(|&(ii, jj)| ii < grid.width && jj < grid.depth)
            .map(|(ii, jj)| band(ii, jj))
            .find(|b| *b != here);
        match next {
            Some(other) if here.max(other).rem_euclid(4) == 0 => scale(c, 0.5),
            Some(_) => scale(c, 0.78),
            None => c,
        }
    });
    let rows: Vec<(Rgb, String)> = (-2..=10)
        .rev()
        .map(|i| i * 32)
        .map(|h| (ramp(as_f32(h) + 0.5), format!("Y {h}")))
        .collect();
    with_legend(&map, &rows)
}

const LAND: Rgb = [176, 176, 168];
const SHALLOW: Rgb = [120, 190, 230];
const DEEP: Rgb = [12, 36, 110];
const RIVER: Rgb = [40, 230, 255];
/// Water depth (blocks) drawn darkest.
const DEEPEST: f32 = 50.0;

fn water(fields: &FieldMaps, sea_level: i32) -> Canvas {
    let map = draw(fields, 0.8, |i, j| {
        let depth = fields.get(Field::WaterLevel, i, j) - fields.get(Field::Height, i, j);
        let river = fields.get(Field::River, i, j).clamp(0.0, 1.0);
        let base = if depth > 0.0 {
            mix(SHALLOW, DEEP, depth / DEEPEST)
        } else {
            LAND
        };
        mix(base, RIVER, river)
    });
    let mut rows = vec![(LAND, "land".to_owned()), (RIVER, "river".to_owned())];
    rows.extend(
        [1, 10, 25, 50].map(|d| (mix(SHALLOW, DEEP, as_f32(d) / DEEPEST), format!("{d} deep"))),
    );
    rows.push((BACKGROUND, format!("sea level {sea_level}")));
    with_legend(&map, &rows)
}

/// Colours of river reaches by Strahler order (1, 2, 3, 4 and higher).
const ORDER_COLORS: [Rgb; 4] = [
    [150, 220, 255],
    [70, 180, 255],
    [30, 110, 240],
    [20, 50, 200],
];
const LAKE: Rgb = [40, 120, 220];
const WATERFALL: Rgb = [255, 70, 60];

/// Pieces each reach's course is drawn with.
const COURSE_STEPS: u32 = 8;

/// The river network: reaches drawn by their width (at least a pixel) and coloured by order
/// over the shaded height, lakes and the sea, waterfalls marked.
fn rivers(fields: &FieldMaps, model: &dyn WorldModel, request: &Request<'_>) -> Canvas {
    let area = request.area;
    let mut map = draw(fields, 0.6, |i, j| {
        let ground = fields.get(Field::Height, i, j);
        let depth = fields.get(Field::WaterLevel, i, j) - ground;
        if depth > 0.0 {
            mix(LAKE, DEEP, depth / DEEPEST)
        } else {
            mix(ramp(ground), [236, 236, 236], 0.35)
        }
    });
    let mut bodies = WaterBodies::default();
    let bounds = Bounds {
        x0: f64::from(area.x0),
        z0: f64::from(area.z0),
        x1: f64::from(area.x1()),
        z1: f64::from(area.z1()),
    };
    model.water_bodies(bounds, &mut bodies);
    let s = f64::from(request.blocks_per_pixel.max(1));
    let pixel = |[x, z]: [f64; 2]| ((x - bounds.x0) / s, (z - bounds.z0) / s);
    let mut reaches = bodies.reaches.clone();
    reaches.sort_by_key(|r| r.order);
    for reach in &reaches {
        let color = ORDER_COLORS[usize::from(reach.order.clamp(1, 4)) - 1];
        let mut last = reach.from;
        for k in 1..=COURSE_STEPS {
            let t = f64::from(k) / f64::from(COURSE_STEPS);
            let next = reach.point(t);
            let radius = (reach.width_at(t) * 0.5 / s).max(0.6);
            stroke(&mut map, pixel(last), pixel(next), radius, color);
            last = next;
        }
    }
    for reach in &reaches {
        if let Some(fall) = reach.fall {
            let (x, y) = pixel(reach.point(f64::from(fall)));
            stroke(&mut map, (x, y), (x, y), 2.5, WATERFALL);
        }
    }
    let mut rows: Vec<(Rgb, String)> = ORDER_COLORS
        .iter()
        .zip(["order 1", "order 2", "order 3", "order 4+"])
        .map(|(c, name)| (*c, name.to_owned()))
        .collect();
    rows.push((LAKE, format!("lakes {}", bodies.lakes.len())));
    rows.push((
        WATERFALL,
        format!(
            "waterfalls {}",
            reaches.iter().filter(|r| r.waterfall()).count()
        ),
    ));
    rows.push((BACKGROUND, format!("reaches {}", reaches.len())));
    with_legend(&map, &rows)
}

/// Distinct colours of wonder kinds, by kind index.
const KIND_COLORS: [Rgb; 17] = [
    [230, 50, 50],
    [250, 150, 30],
    [245, 225, 40],
    [50, 180, 70],
    [40, 205, 225],
    [50, 90, 240],
    [160, 70, 230],
    [240, 90, 190],
    [130, 60, 30],
    [255, 255, 255],
    [150, 230, 60],
    [255, 140, 120],
    [0, 120, 110],
    [120, 0, 60],
    [100, 100, 255],
    [0, 0, 0],
    [190, 150, 110],
];
const CANDIDATE: Rgb = [70, 70, 70];
const OUTLINE: Rgb = [20, 20, 20];

/// The wonders over the shaded height and water: each footprint tinted in its kind's colour
/// with a dot at its centre (legendary wonders larger, ringed), and every candidate of the
/// wonder grid as a small grey dot, whether a wonder stands there or not.
fn wonders(fields: &FieldMaps, request: &Request<'_>, wonders: &Wonders) -> Canvas {
    let area = request.area;
    let mut map = draw(fields, 0.6, |i, j| {
        let ground = fields.get(Field::Height, i, j);
        let depth = fields.get(Field::WaterLevel, i, j) - ground;
        if depth > 0.0 {
            mix(SHALLOW, DEEP, depth / DEEPEST)
        } else {
            mix(ramp(ground), [236, 236, 236], 0.55)
        }
    });
    let blocks = [area.x0, area.z0, area.x1(), area.z1()];
    let s = f64::from(request.blocks_per_pixel.max(1));
    let pixel = |x: i32, z: i32| {
        (
            (f64::from(x) - f64::from(area.x0)) / s,
            (f64::from(z) - f64::from(area.z0)) / s,
        )
    };
    let mut candidates = Vec::new();
    wonders.candidates(blocks, &mut candidates);
    for c in &candidates {
        let p = pixel(c.x, c.z);
        stroke(&mut map, p, p, 2.0, CANDIDATE);
    }
    let mut found = Vec::new();
    wonders.around(blocks, &mut found);
    let color = |kind: u16| KIND_COLORS[usize::from(kind) % KIND_COLORS.len()];
    for w in &found {
        tint(
            &mut map,
            pixel(w.x, w.z),
            f64::from(w.radius) / s,
            color(w.kind),
        );
    }
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for w in &found {
        let legendary = wonders
            .kind(w.kind)
            .is_some_and(|k| k.tier() == WonderTier::Legendary);
        let p = pixel(w.x, w.z);
        let r = if legendary { 6.0 } else { 3.5 };
        stroke(&mut map, p, p, r + 1.2, OUTLINE);
        stroke(&mut map, p, p, r, color(w.kind));
        match counts.iter_mut().find(|(k, _)| *k == w.kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((w.kind, 1)),
        }
    }
    counts.sort_unstable();
    let mut rows: Vec<(Rgb, String)> = counts
        .iter()
        .map(|&(kind, n)| {
            let name = wonders.kind(kind).map_or("?", |k| k.name());
            (color(kind), format!("{name} {n}"))
        })
        .collect();
    rows.push((CANDIDATE, format!("grid candidates {}", candidates.len())));
    with_legend(&map, &rows)
}

/// Colours of the province characters, by [`Character::ALL`].
const CHARACTER_COLORS: [Rgb; 8] = [
    [120, 178, 86],
    [196, 104, 92],
    [96, 186, 168],
    [80, 120, 210],
    [230, 120, 40],
    [200, 230, 250],
    [226, 200, 120],
    [150, 150, 150],
];

/// The cave plan over the land: each column in the colour of its provinces' blended
/// characters, sea darker; each cavern's box tinted in its kind's colour with a dot at its
/// centre (legendary caverns larger), and every candidate of the cave grid as a small grey dot.
fn caves(fields: &FieldMaps, request: &Request<'_>, caves: &Caves) -> Canvas {
    let area = request.area;
    let grid = fields.grid();
    let mixes: Vec<_> = (0..grid.depth)
        .flat_map(|j| (0..grid.width).map(move |i| (i, j)))
        .map(|(i, j)| caves.province(grid.x(i), grid.z(j)))
        .collect();
    let mut shares = [0.0_f64; 8];
    for mix in &mixes {
        shares[mix.dominant() as usize] += 1.0;
    }
    let mut map = draw(fields, 0.4, |i, j| {
        let mut color = [0.0_f32; 3];
        for (k, w) in mixes[j * grid.width + i].weights.iter().enumerate() {
            for (c, v) in color.iter_mut().zip(CHARACTER_COLORS[k]) {
                *c += w * as_f32(i32::from(v));
            }
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a colour channel"
        )]
        let color = color.map(|c| c.round().clamp(0.0, 255.0) as u8);
        let sea = fields.get(Field::WaterLevel, i, j) > fields.get(Field::Height, i, j);
        if sea { scale(color, 0.55) } else { color }
    });
    let blocks = [area.x0, area.z0, area.x1(), area.z1()];
    let s = f64::from(request.blocks_per_pixel.max(1));
    let pixel = |x: i32, z: i32| {
        (
            (f64::from(x) - f64::from(area.x0)) / s,
            (f64::from(z) - f64::from(area.z0)) / s,
        )
    };
    let mut candidates = Vec::new();
    caves.plan().candidates(blocks, &mut candidates);
    for (_, c) in &candidates {
        let p = pixel(c.x, c.z);
        stroke(&mut map, p, p, 1.5, CANDIDATE);
    }
    let mut found = Vec::new();
    caves.caves_in(blocks, &mut found);
    let color = |kind: u16| KIND_COLORS[usize::from(kind) % KIND_COLORS.len()];
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for c in found.iter().map(|s| &s.cavern) {
        tint(
            &mut map,
            pixel(c.x, c.z),
            f64::from(c.radius) / s,
            color(c.kind),
        );
    }
    for c in found.iter().map(|s| &s.cavern) {
        let p = pixel(c.x, c.z);
        let r = if c.tier == CaveTier::Legendary {
            6.0
        } else {
            3.0
        };
        stroke(&mut map, p, p, r + 1.2, OUTLINE);
        stroke(&mut map, p, p, r, color(c.kind));
        match counts.iter_mut().find(|(k, _)| *k == c.kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((c.kind, 1)),
        }
    }
    counts.sort_unstable();
    let total = shares.iter().sum::<f64>().max(1.0);
    let mut rows: Vec<(Rgb, String)> = Character::ALL
        .iter()
        .zip(shares)
        .map(|(c, n)| {
            (
                CHARACTER_COLORS[*c as usize],
                format!("{} {:.0}%", c.name(), 100.0 * n / total),
            )
        })
        .collect();
    rows.extend(counts.iter().map(|&(kind, n)| {
        let name = CavePlan::kind(kind).map_or("?", |k| k.name());
        (color(kind), format!("{name} {n}"))
    }));
    rows.push((CANDIDATE, format!("grid candidates {}", candidates.len())));
    with_legend(&map, &rows)
}

/// Blends `color` into the disc of `radius` pixels around `centre`, with a darker rim.
fn tint(map: &mut Canvas, centre: (f64, f64), radius: f64, color: Rgb) {
    let reach = radius.ceil() + 1.0;
    let mut dy = -reach;
    while dy <= reach {
        let mut dx = -reach;
        while dx <= reach {
            let (x, y) = ((centre.0 + dx).floor(), (centre.1 + dy).floor());
            let d = (x + 0.5 - centre.0).hypot(y + 0.5 - centre.1);
            if d <= radius
                && let (Ok(x), Ok(y)) = (usize::try_from(to_i64(x)), usize::try_from(to_i64(y)))
            {
                let rim = d > radius - 1.5;
                map.blend(
                    x,
                    y,
                    if rim { scale(color, 0.6) } else { color },
                    if rim { 0.9 } else { 0.35 },
                );
            }
            dx += 1.0;
        }
        dy += 1.0;
    }
}

/// A line from `a` to `b` (pixels) as wide as `2 radius`, with round ends.
fn stroke(map: &mut Canvas, a: (f64, f64), b: (f64, f64), radius: f64, color: Rgb) {
    let length = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let steps = (length / 0.5).ceil().max(1.0);
    let reach = radius.ceil();
    let mut k = 0.0;
    while k <= steps {
        let (cx, cy) = (a.0 + (b.0 - a.0) * k / steps, a.1 + (b.1 - a.1) * k / steps);
        let mut dy = -reach;
        while dy <= reach {
            let mut dx = -reach;
            while dx <= reach {
                let (x, y) = ((cx + dx).floor(), (cy + dy).floor());
                let (px, py) = (x + 0.5 - cx, y + 0.5 - cy);
                if px * px + py * py <= radius * radius
                    && let (Ok(x), Ok(y)) = (usize::try_from(to_i64(x)), usize::try_from(to_i64(y)))
                {
                    map.set(x, y, color);
                }
                dx += 1.0;
            }
            dy += 1.0;
        }
        k += 1.0;
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pixel coordinates are clamped first"
)]
fn to_i64(v: f64) -> i64 {
    v.clamp(-1e9, 1e9) as i64
}

fn landform(fields: &FieldMaps, model: &dyn WorldModel) -> Canvas {
    let grid = fields.grid();
    let color = |index: u16| LANDFORM_COLORS[usize::from(index) % LANDFORM_COLORS.len()];
    let index = |i: usize, j: usize| landform_index(fields.get(Field::Landform, i, j));
    let mut counts: Vec<u64> = Vec::new();
    for j in 0..grid.depth {
        for &v in fields.row(Field::Landform, j) {
            let k = usize::from(landform_index(v));
            if counts.len() <= k {
                counts.resize(k + 1, 0);
            }
            counts[k] += 1;
        }
    }
    let map = draw(fields, 0.6, |i, j| color(index(i, j)));
    let total = counts.iter().sum::<u64>().max(1);
    let rows: Vec<(Rgb, String)> = (0..u16::MAX)
        .map_while(|k| model.landform_name(k).map(|name| (k, name)))
        .map(|(k, name)| {
            let count = counts.get(usize::from(k)).copied().unwrap_or(0);
            let percent = share(count, total) * 100.0;
            (color(k), format!("{name} {percent:.1}%"))
        })
        .collect();
    with_legend(&map, &rows)
}

fn biomes(fields: &FieldMaps, table: &BiomeTable) -> Canvas {
    let grid = fields.grid();
    let layer = table.layer(0.0);
    let names = table.names();
    let mut counts = vec![0_u64; names.len()];
    let mut ids = Vec::with_capacity(grid.width * grid.depth);
    for j in 0..grid.depth {
        let rows = BIOME_INPUTS.map(|f| fields.row(f, j));
        for i in 0..grid.width {
            let id = layer.biome(rows.map(|r| r.get(i).copied().unwrap_or(0.0)));
            if let Some(n) = counts.get_mut(usize::from(id)) {
                *n += 1;
            }
            ids.push(id);
        }
    }
    let color = |id: u16| biome::colors(names.get(usize::from(id)).map_or("", String::as_str)).map;
    let map = draw(fields, 0.4, |i, j| color(ids[j * grid.width + i]));
    let total = counts.iter().sum::<u64>().max(1);
    let mut order: Vec<usize> = (0..names.len()).filter(|b| counts[*b] > 0).collect();
    order.sort_by(|a, b| counts[*b].cmp(&counts[*a]).then(a.cmp(b)));
    let rows: Vec<(Rgb, String)> = order
        .into_iter()
        .map(|b| {
            let name = names[b].strip_prefix("minecraft:").unwrap_or(&names[b]);
            let percent = share(counts[b], total) * 100.0;
            (
                biome::colors(&names[b]).map,
                format!("{name} {percent:.1}%"),
            )
        })
        .collect();
    with_legend(&map, &rows)
}

/// A landform index stored as a field value.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "landform fields hold small whole numbers"
)]
fn landform_index(v: f32) -> u16 {
    v.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

/// The colours of a scalar field from its lowest to its highest value, and that range.
fn scale_of(field: Field) -> ([Rgb; 3], f32, f32) {
    match field {
        Field::Temperature => ([[40, 80, 200], [236, 236, 220], [210, 50, 30]], -1.0, 1.0),
        Field::Humidity => ([[180, 130, 60], [236, 230, 200], [30, 140, 60]], -1.0, 1.0),
        Field::River => ([[30, 30, 40], [40, 120, 200], [40, 230, 255]], 0.0, 1.0),
        Field::Continentalness => ([[90, 40, 140], [236, 236, 236], [226, 140, 40]], -1.2, 1.0),
        Field::Height | Field::WaterLevel => {
            ([[10, 20, 80], [120, 180, 120], [255; 3]], -64.0, 320.0)
        }
        _ => ([[90, 40, 140], [236, 236, 236], [226, 140, 40]], -1.0, 1.0),
    }
}

fn scalar(fields: &FieldMaps, field: Field) -> Canvas {
    let ([low, middle, high], min, max) = scale_of(field);
    let color = |v: f32| {
        let t = ((v - min) / (max - min)).clamp(0.0, 1.0) * 2.0;
        if t < 1.0 {
            mix(low, middle, t)
        } else {
            mix(middle, high, t - 1.0)
        }
    };
    let map = draw(fields, 0.4, |i, j| color(fields.get(field, i, j)));
    let rows: Vec<(Rgb, String)> = (0..=8)
        .rev()
        .map(|k| min + (max - min) * as_f32(k) / 8.0)
        .map(|v| (color(v), format!("{} {v:.2}", field.name())))
        .collect();
    with_legend(&map, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_names_resolve() {
        assert_eq!(parse_maps(None).unwrap().len(), 5);
        assert_eq!(
            parse_maps(Some("water,erosion,water")).unwrap(),
            [Map::Water, Map::Scalar(Field::Erosion)]
        );
        assert_eq!(parse_maps(Some("climate")).unwrap().len(), 5);
        assert_eq!(parse_maps(Some("wonders")).unwrap(), [Map::Wonders]);
        assert!(parse_maps(Some("lava")).is_err());
    }
}
