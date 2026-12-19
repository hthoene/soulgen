//! A vertical cut through the world along a straight line: rivers, caves, layers and ores
//! as they are, with a height scale and the sea level marked.

use std::path::Path;

use crate::canvas::{BACKGROUND, Canvas, INK, text_height, text_width};
use crate::material::{Kind, Material, Rgb, as_f32, mix, scale};
use crate::world::{ChunkIds, Id, Loader, Registry, Resolver, World};

/// Where and how to cut.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cut {
    pub(crate) from: (i32, i32),
    pub(crate) to: (i32, i32),
    /// Lowest and highest block y drawn; `None` fits them to the world and the terrain.
    pub(crate) ymin: Option<i32>,
    pub(crate) ymax: Option<i32>,
    /// Pixels per block.
    pub(crate) zoom: usize,
}

const SEA_LEVEL: i32 = 63;
/// The lowest and highest block y of the Overworld.
pub(crate) const WORLD_MIN: i32 = -64;
pub(crate) const WORLD_MAX: i32 = 319;
const CAVE_AIR: Rgb = [22, 22, 26];

/// The block columns along the line from `a` to `b` (Bresenham), both ends included.
pub(crate) fn line(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let (dx, dz) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
    let (sx, sz) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let (mut x, mut z, mut err) = (a.0, a.1, dx + dz);
    let mut out = Vec::with_capacity(usize::try_from(dx.max(-dz)).unwrap_or(0) + 1);
    loop {
        out.push((x, z));
        if (x, z) == b {
            return out;
        }
        let e2 = 2 * err;
        if e2 >= dz {
            err += dz;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            z += sz;
        }
    }
}

/// Renders the cut to a PNG file.
pub(crate) fn render(
    world: &World,
    cut: Cut,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let registry = Registry::default();
    let mut resolver = Resolver::new(&registry);
    let mut loader = Loader::default();
    let points = line(cut.from, cut.to);
    // Each point's column from the top of the world down, in block ids.
    let (world_min, world_max) = (WORLD_MIN, WORLD_MAX);
    let mut columns: Vec<Option<Vec<Id>>> = Vec::with_capacity(points.len());
    let mut current: Option<ChunkIds> = None;
    for &(x, z) in &points {
        let pos = (x >> 4, z >> 4);
        if current.as_ref().is_none_or(|c| c.pos != pos) {
            current = Some(ChunkIds::load(world, &mut loader, &mut resolver, pos));
        }
        let Some(chunk) = current.as_ref().filter(|c| c.sections.is_some()) else {
            columns.push(None);
            continue;
        };
        let (lx, lz) = (
            usize::try_from(x & 15).unwrap_or(0),
            usize::try_from(z & 15).unwrap_or(0),
        );
        let air = resolver.air();
        columns.push(Some(
            (world_min..=world_max)
                .rev()
                .map(|y| chunk.at(lx, y, lz).unwrap_or(air))
                .collect(),
        ));
    }
    save_columns(&columns, &registry.materials(), cut, out)
}

/// Draws `columns` (material ids from the top of the world down, one per point of the cut; `None`
/// where nothing is known) to a PNG file.
pub(crate) fn save_columns(
    columns: &[Option<Vec<Id>>],
    materials: &[Material],
    cut: Cut,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let (world_min, world_max) = (WORLD_MIN, WORLD_MAX);
    let top_used = columns
        .iter()
        .flatten()
        .filter_map(|c| {
            c.iter()
                .position(|id| materials[usize::from(*id)].kind != Kind::Air)
        })
        .min()
        .map_or(world_max, |i| world_max - i32::try_from(i).unwrap_or(0));
    let ymax = cut.ymax.unwrap_or((top_used + 8).min(world_max));
    let ymin = cut.ymin.unwrap_or(world_min).max(world_min);
    let canvas = draw(columns, materials, (world_max, ymin, ymax), cut);
    canvas.save(out)
}

fn draw(
    columns: &[Option<Vec<Id>>],
    materials: &[Material],
    (top, ymin, ymax): (i32, i32, i32),
    cut: Cut,
) -> Canvas {
    const SIZE: usize = 2;
    let zoom = cut.zoom.max(1);
    let rows = usize::try_from(ymax - ymin + 1).unwrap_or(1);
    let margin = text_width("-64", SIZE) + 16;
    let footer = text_height(SIZE) + 14;
    let (w, h) = (columns.len() * zoom, rows * zoom);
    let mut canvas = Canvas::new(margin + w + 8, h + footer + 8, BACKGROUND);
    for (i, column) in columns.iter().enumerate() {
        let Some(column) = column else { continue };
        let colors = column_colors(column, materials, top);
        for (row, y) in (ymin..=ymax).rev().enumerate() {
            let c = colors[usize::try_from(top - y).unwrap_or(0)];
            canvas.fill_rect(margin + i * zoom, 4 + row * zoom, zoom, zoom, c);
        }
    }
    // Height scale every 16 blocks, labelled every 32, and the sea level.
    for y in (ymin..=ymax).filter(|y| y.rem_euclid(16) == 0) {
        let row = 4 + usize::try_from(ymax - y).unwrap_or(0) * zoom;
        canvas.fill_rect(margin - 6, row, 6, 1, INK);
        if y.rem_euclid(32) == 0 {
            let label = y.to_string();
            canvas.text(
                margin - 8 - text_width(&label, SIZE),
                row.saturating_sub(text_height(SIZE) / 2),
                &label,
                SIZE,
                INK,
            );
        }
    }
    if (ymin..=ymax).contains(&SEA_LEVEL) {
        let row = 4 + usize::try_from(ymax - SEA_LEVEL).unwrap_or(0) * zoom + zoom;
        for x in (0..w).step_by(6) {
            for dx in 0..3 {
                canvas.blend(margin + x + dx, row, [255, 255, 255], 0.6);
            }
        }
    }
    let text = format!(
        "SECTION {},{} TO {},{}  {} BLOCKS  1 BLOCK = {} PX",
        cut.from.0,
        cut.from.1,
        cut.to.0,
        cut.to.1,
        columns.len(),
        zoom
    );
    canvas.text(margin, h + 14, &text, SIZE, INK);
    canvas
}

/// Colours of one column (ids from the top of the world down), in the same order.
fn column_colors(column: &[Id], materials: &[Material], top: i32) -> Vec<Rgb> {
    let mut out = Vec::with_capacity(column.len());
    let mut surface: Option<i32> = None;
    let mut water_top: Option<i32> = None;
    let mut above = Kind::Air;
    for (i, id) in column.iter().enumerate() {
        let y = top - i32::try_from(i).unwrap_or(0);
        let m = materials[usize::from(*id)];
        let c = match m.kind {
            Kind::Air => {
                water_top = None;
                if surface.is_some() { CAVE_AIR } else { sky(y) }
            }
            Kind::Water | Kind::WaterPlant => {
                surface.get_or_insert(y);
                let depth = y - *water_top.get_or_insert(y);
                let water = scale(m.top, 1.0 - 0.5 * (as_f32(-depth) / 40.0).min(1.0));
                if m.kind == Kind::WaterPlant {
                    mix(water, m.top, 0.6)
                } else {
                    water
                }
            }
            Kind::Cover => m.top,
            Kind::Solid | Kind::Trunk | Kind::Foliage => {
                surface.get_or_insert(y);
                water_top = None;
                // The top face where the block lies open, the side elsewhere.
                let face = if matches!(above, Kind::Air | Kind::Cover | Kind::Water) {
                    m.top
                } else {
                    m.side
                };
                let speckle = 1.0 + 0.05 * (hash(i32::try_from(i).unwrap_or(0), y) - 0.5);
                scale(face, speckle)
            }
        };
        above = m.kind;
        out.push(c);
    }
    out
}

/// Sky colour: lighter towards the horizon (low y).
fn sky(y: i32) -> Rgb {
    mix([168, 204, 236], [110, 156, 220], (as_f32(y) - 40.0) / 280.0)
}

/// A pseudo-random value in 0..1 for texture.
pub(crate) fn hash(a: i32, b: i32) -> f32 {
    let h = (a.cast_unsigned().wrapping_mul(0x9E37_79B1)
        ^ b.cast_unsigned().wrapping_mul(0x85EB_CA77))
    .rotate_left(13);
    let h = h.wrapping_mul(0xC2B2_AE3D);
    f32::from(u16::try_from(h >> 16).unwrap_or(0)) / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_includes_both_ends_and_steps_one_block() {
        let points = line((0, 0), (5, -3));
        assert_eq!(points.first(), Some(&(0, 0)));
        assert_eq!(points.last(), Some(&(5, -3)));
        assert_eq!(points.len(), 6);
    }
}
