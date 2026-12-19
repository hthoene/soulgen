//! Field maps: pictures of SoulGen's world model (height, water, climate, landforms) straight
//! from the generator, without a server or a world folder: previews of terrain before any chunk
//! is generated.

use std::path::Path;

use soulgen_core::field::{Field, FieldMaps, FieldSet, Grid, WorldModel};

use crate::canvas::{BACKGROUND, Canvas};
use crate::maps::{contour_band, ramp, share, with_footer, with_legend};
use crate::material::{Rgb, as_f32, mix, scale};
use crate::world::Area;

/// The maps drawn when `--only` is not given.
const DEFAULT_MAPS: &str = "height,water,temperature,humidity,landform";

/// Distinct colours of landforms, by index.
const LANDFORM_COLORS: [Rgb; 10] = [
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
    /// One field on a colour scale.
    Scalar(Field),
}

impl Map {
    fn name(self) -> &'static str {
        match self {
            Self::Height => "height",
            Self::Water => "water",
            Self::Landform => "landform",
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
            Self::Scalar(field) => base.with(field),
        }
    }
}

/// The maps named in `only` (comma-separated: `height`, `water`, `landform`, `climate` or any
/// field name), the default set if `None`.
pub(crate) fn parse_maps(only: Option<&str>) -> Result<Vec<Map>, String> {
    let mut maps = Vec::new();
    for name in only.unwrap_or(DEFAULT_MAPS).split(',').map(str::trim) {
        let add = match name {
            "height" => vec![Map::Height],
            "water" => vec![Map::Water],
            "landform" => vec![Map::Landform],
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
                        "unknown field map {other} (height, water, landform, climate, {})",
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
            Map::Scalar(field) => scalar(&fields, *field),
        };
        with_footer(&picture, &request.caption)
            .save(&out_dir.join(format!("{}.png", map.name())))?;
    }
    Ok(())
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
        assert!(parse_maps(Some("lava")).is_err());
    }
}
