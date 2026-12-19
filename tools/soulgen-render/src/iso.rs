//! An isometric view of an area, cut out of the world like a diorama: every block a small
//! cube with lit top and shaded sides, translucent water, shadows under trees and overhangs,
//! and the cut faces at the front showing the ground and the water depth.

use std::path::Path;

use crate::canvas::{BACKGROUND, Canvas, INK, text_height};
use crate::material::{Kind, Material, as_f32, scale, to_u8};
use crate::section::hash;
use crate::world::{Area, ChunkIds, Id, Loader, Registry, Resolver, World, parallel};

/// What to show and how.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub(crate) area: Area,
    /// Lowest and highest block y drawn; `None` fits them to the terrain.
    pub(crate) ymin: Option<i32>,
    pub(crate) ymax: Option<i32>,
    /// Pixels per block edge (half the width of a cube).
    pub(crate) block: usize,
    /// Quarter turns: looking from the south-east, south-west, north-west, north-east.
    pub(crate) rotate: u8,
}

const DIRECTIONS: [&str; 4] = ["SOUTH-EAST", "SOUTH-WEST", "NORTH-WEST", "NORTH-EAST"];

/// The loaded blocks of the area, addressed in view coordinates.
struct Volume {
    area: Area,
    rotate: u8,
    chunks: Vec<ChunkIds>,
    chunks_x: usize,
    air: Id,
    /// View size (width along screen right-down, depth along screen left-down).
    vw: usize,
    vd: usize,
}

impl Volume {
    fn get(&self, vx: usize, y: i32, vz: usize) -> Id {
        let (w, d) = (self.area.width as usize, self.area.depth as usize);
        let (x, z) = match self.rotate {
            1 => (w - 1 - vz, vx),
            2 => (w - 1 - vx, d - 1 - vz),
            3 => (vz, d - 1 - vx),
            _ => (vx, vz),
        };
        let (bx, bz) = (self.area.x0 + to_i32(x), self.area.z0 + to_i32(z));
        let (cx, cz) = (
            bx.div_euclid(16) - self.area.x0.div_euclid(16),
            bz.div_euclid(16) - self.area.z0.div_euclid(16),
        );
        let chunk = &self.chunks
            [usize::try_from(cz).unwrap_or(0) * self.chunks_x + usize::try_from(cx).unwrap_or(0)];
        let (lx, lz) = (
            usize::try_from(bx & 15).unwrap_or(0),
            usize::try_from(bz & 15).unwrap_or(0),
        );
        chunk.at(lx, y, lz).unwrap_or(self.air)
    }
}

fn to_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

fn opaque(kind: Kind) -> bool {
    matches!(kind, Kind::Solid | Kind::Trunk | Kind::Foliage)
}

fn wet(kind: Kind) -> bool {
    matches!(kind, Kind::Water | Kind::WaterPlant)
}

/// Renders the view to a PNG file.
pub(crate) fn render(
    world: &World,
    view: View,
    threads: usize,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let registry = Registry::default();
    let area = view.area;
    let chunk_list: Vec<(i32, i32)> = area.chunks().collect();
    let mut chunks: Vec<Option<ChunkIds>> = (0..chunk_list.len()).map(|_| None).collect();
    let init = || (Loader::default(), Resolver::new(&registry));
    let work = |(loader, resolver): &mut (Loader, Resolver<'_>), job: usize| {
        ChunkIds::load(world, loader, resolver, chunk_list[job])
    };
    parallel(chunk_list.len(), threads, init, work, |job, ids| {
        chunks[job] = Some(ids);
    });
    let chunks = chunks.into_iter().flatten().collect();
    render_chunks(&registry, chunks, view, out)
}

/// Renders the view of already resolved chunks (every chunk of the area, in the order of
/// [`Area::chunks`]) to a PNG file.
pub(crate) fn render_chunks(
    registry: &Registry,
    chunks: Vec<ChunkIds>,
    view: View,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let area = view.area;
    let chunks_x =
        usize::try_from((area.x1() - 1).div_euclid(16) - area.x0.div_euclid(16) + 1).unwrap_or(1);
    let air = Resolver::new(registry).air();
    let materials = registry.materials();
    let (vw, vd) = if view.rotate % 2 == 1 {
        (area.depth as usize, area.width as usize)
    } else {
        (area.width as usize, area.depth as usize)
    };
    let volume = Volume {
        area,
        rotate: view.rotate % 4,
        chunks,
        chunks_x,
        air,
        vw,
        vd,
    };
    let tops = column_tops(&volume, &materials);
    let ymax = view
        .ymax
        .unwrap_or_else(|| tops.iter().map(|t| t.0).max().unwrap_or(64) + 1)
        .min(319);
    let ymin = view
        .ymin
        .unwrap_or_else(|| tops.iter().map(|t| t.1).min().unwrap_or(0) - 12)
        .max(-64);
    let faces = faces(&volume, &materials, &tops, (ymin, ymax));
    let picture = draw(
        &faces,
        &materials,
        &volume,
        (ymin, ymax),
        view.block.max(2) / 2 * 2,
    );
    let text = format!(
        "ISO X {}..{} Z {}..{}  Y {}..{}  FROM {}",
        area.x0,
        area.x1(),
        area.z0,
        area.z1(),
        ymin,
        ymax,
        DIRECTIONS[usize::from(view.rotate % 4)]
    );
    let mut out_canvas = Canvas::new(
        picture.width,
        picture.height + text_height(2) + 16,
        BACKGROUND,
    );
    out_canvas.paste(&picture, 0, 0);
    out_canvas.text(8, picture.height + 8, &text, 2, INK);
    out_canvas.save(out)
}

/// Per column (view order): the highest non-air block, the highest opaque or water block (the
/// ground the light reaches) and the highest opaque block (what casts shade).
fn column_tops(volume: &Volume, materials: &[Material]) -> Vec<(i32, i32, i32)> {
    let mut tops = Vec::with_capacity(volume.vw * volume.vd);
    for vz in 0..volume.vd {
        for vx in 0..volume.vw {
            let (mut any, mut ground, mut shade) = (None, None, None);
            for y in (-64..320).rev() {
                let kind = materials[usize::from(volume.get(vx, y, vz))].kind;
                if kind == Kind::Air {
                    continue;
                }
                any.get_or_insert(y);
                if opaque(kind) {
                    shade.get_or_insert(y);
                }
                if opaque(kind) || wet(kind) {
                    ground.get_or_insert(y);
                }
                if kind == Kind::Solid {
                    break;
                }
            }
            let ground = ground.unwrap_or(-64);
            tops.push((
                any.unwrap_or(-64),
                ground.min(shade.unwrap_or(ground)),
                shade.unwrap_or(-65),
            ));
        }
    }
    tops
}

/// What of a block is drawn.
#[derive(Debug, Clone, Copy)]
struct Face {
    /// Painter's order: higher is nearer.
    depth: u32,
    vx: u16,
    vz: u16,
    y: i16,
    id: Id,
    /// [`TOP`], [`LEFT`], [`RIGHT`], [`THIN`], [`TUFT`].
    parts: u8,
    /// Opacity (water, covers), 0..=255.
    alpha: u8,
    /// Brightness of the top in 1/255 (shade, ambient occlusion).
    light: u8,
}

const TOP: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 4;
const THIN: u8 = 8;
const TUFT: u8 = 16;
/// The left or right side lies in the shade of the neighbouring column.
const LEFT_SHADE: u8 = 32;
const RIGHT_SHADE: u8 = 64;

fn faces(
    volume: &Volume,
    materials: &[Material],
    tops: &[(i32, i32, i32)],
    (ymin, ymax): (i32, i32),
) -> Vec<Face> {
    let (vw, vd) = (volume.vw, volume.vd);
    let kind_at = |vx: usize, y: i32, vz: usize| {
        if y > ymax {
            Kind::Air
        } else {
            materials[usize::from(volume.get(vx, y, vz))].kind
        }
    };
    let shade_top = |vx: usize, vz: usize| tops[vz * vw + vx].2;
    let mut out = Vec::new();
    for vz in 0..vd {
        for vx in 0..vw {
            for y in ymin..=tops[vz * vw + vx].0.min(ymax) {
                let id = volume.get(vx, y, vz);
                let m = materials[usize::from(id)];
                if m.kind == Kind::Air {
                    continue;
                }
                let up = kind_at(vx, y + 1, vz);
                let east = (vx + 1 < vw).then(|| kind_at(vx + 1, y, vz));
                let south = (vz + 1 < vd).then(|| kind_at(vx, y, vz + 1));
                let (mut parts, mut alpha) = (0, 255);
                match m.kind {
                    Kind::Air => {}
                    Kind::Solid | Kind::Trunk | Kind::Foliage => {
                        if !opaque(up) {
                            parts |= TOP;
                        }
                        if south.is_none_or(|k| !opaque(k)) {
                            parts |= LEFT;
                        }
                        if east.is_none_or(|k| !opaque(k)) {
                            parts |= RIGHT;
                        }
                    }
                    Kind::Water | Kind::WaterPlant => {
                        if !opaque(up) && !wet(up) {
                            parts |= TOP;
                        }
                        if south.is_none_or(|k| k == Kind::Air) {
                            parts |= LEFT;
                        }
                        if east.is_none_or(|k| k == Kind::Air) {
                            parts |= RIGHT;
                        }
                        let below = (1..24).take_while(|d| wet(kind_at(vx, y - d, vz))).count();
                        alpha = 110 + u8::try_from(below.min(14) * 9).unwrap_or(0);
                    }
                    Kind::Cover => {
                        parts = if m.cover >= 200 { THIN } else { TUFT };
                        alpha = m.cover.max(140);
                    }
                }
                if parts == 0 {
                    continue;
                }
                // Light: shade under anything opaque above, darker corners next to higher blocks.
                let mut light = if y < shade_top(vx, vz) { 0.62 } else { 1.0 };
                let neighbours = [
                    (vx.wrapping_sub(1), vz),
                    (vx + 1, vz),
                    (vx, vz.wrapping_sub(1)),
                    (vx, vz + 1),
                ];
                let occluding = neighbours
                    .iter()
                    .filter(|&&(nx, nz)| nx < vw && nz < vd && opaque(kind_at(nx, y + 1, nz)))
                    .count();
                light *= 1.0 - 0.07 * as_f32(to_i32(occluding));
                if vz + 1 < vd && shade_top(vx, vz + 1) > y {
                    parts |= LEFT_SHADE;
                }
                if vx + 1 < vw && shade_top(vx + 1, vz) > y {
                    parts |= RIGHT_SHADE;
                }
                out.push(Face {
                    depth: u32::try_from(vx + vz).unwrap_or(0)
                        + u32::try_from(y - ymin).unwrap_or(0),
                    vx: u16::try_from(vx).unwrap_or(0),
                    vz: u16::try_from(vz).unwrap_or(0),
                    y: i16::try_from(y).unwrap_or(0),
                    id,
                    parts,
                    alpha,
                    light: to_u8(light * 255.0),
                });
            }
        }
    }
    out.sort_unstable_by_key(|f| f.depth);
    out
}

/// Which face of the cube sprite a pixel belongs to: 0 none, else [`TOP`], [`LEFT`] or
/// [`RIGHT`]; plus whether it lies on the top face's rim.
fn sprite(s: usize) -> Vec<(u8, bool)> {
    let size = 2 * s;
    let s2 = as_f32(to_i32(s));
    let part = |u: usize, v: usize| {
        let (px, py) = (as_f32(to_i32(u)) - s2 + 0.5, as_f32(to_i32(v)) + 0.5);
        let half = px.abs() / 2.0;
        if py >= half && py < s2 - half {
            TOP
        } else if py >= s2 - half && py < 2.0 * s2 - half {
            if px < 0.0 { LEFT } else { RIGHT }
        } else {
            0
        }
    };
    let mut out = Vec::with_capacity(size * size);
    for v in 0..size {
        for u in 0..size {
            let p = part(u, v);
            let rim = p == TOP
                && [
                    (u.wrapping_sub(1), v),
                    (u + 1, v),
                    (u, v.wrapping_sub(1)),
                    (u, v + 1),
                ]
                .iter()
                .any(|&(uu, vv)| uu >= size || vv >= size || part(uu, vv) != TOP);
            out.push((p, rim));
        }
    }
    out
}

fn draw(
    faces: &[Face],
    materials: &[Material],
    volume: &Volume,
    (ymin, ymax): (i32, i32),
    s: usize,
) -> Canvas {
    const PAD: usize = 16;
    let (vw, vd) = (volume.vw, volume.vd);
    let rows = usize::try_from(ymax - ymin + 2).unwrap_or(1);
    let (ox, oy) = (vd * s + PAD, rows * s + PAD);
    let (width, height) = (
        (vw + vd) * s + 2 * PAD,
        (vw + vd) * s / 2 + rows * s + 2 * PAD,
    );
    let mut canvas = Canvas::new(width, height, BACKGROUND);
    let mask = sprite(s);
    let size = 2 * s;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for f in faces {
        let m = materials[usize::from(f.id)];
        let (vx, vz) = (usize::from(f.vx), usize::from(f.vz));
        let level = usize::try_from(i32::from(f.y) - ymin + 1).unwrap_or(0);
        // Top vertex of the cube's top face.
        let px = ox + vx * s - vz * s;
        let py = oy + (vx + vz) * s / 2 - level * s;
        let noise = 0.94
            + 0.12
                * hash(
                    i32::from(f.vx) * 31 + i32::from(f.y),
                    i32::from(f.vz) * 17 - i32::from(f.y),
                );
        let light = f32::from(f.light) / 255.0;
        let alpha = f32::from(f.alpha) / 255.0;
        if f.parts & TUFT != 0 {
            let c = scale(m.top, noise * light);
            let base = py + s + s / 2;
            for dy in 0..(s * 2 / 3).max(1) {
                for dx in [s - 1, s] {
                    canvas.blend(px - s + dx, base - dy, c, alpha);
                }
            }
            continue;
        }
        let drop = if f.parts & THIN == 0 {
            0
        } else {
            s - (s / 8).max(1)
        };
        for v in 0..size {
            for u in 0..size {
                let (part, rim) = mask[v * size + u];
                let wanted = if f.parts & THIN != 0 {
                    part == TOP
                } else {
                    part != 0 && f.parts & part != 0
                };
                if !wanted {
                    continue;
                }
                let shade = match part {
                    TOP => light * if rim && s >= 4 { 0.9 } else { 1.0 },
                    LEFT => 0.8 * if f.parts & LEFT_SHADE != 0 { 0.8 } else { 1.0 },
                    _ => 0.64 * if f.parts & RIGHT_SHADE != 0 { 0.8 } else { 1.0 },
                };
                let base = if part == TOP { m.top } else { m.side };
                let c = scale(base, shade * noise);
                let (x, y) = (px - s + u, py + v + drop);
                if alpha >= 1.0 {
                    canvas.set(x, y, c);
                } else {
                    canvas.blend(x, y, c, alpha);
                }
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x0 > x1 {
        return canvas;
    }
    let (x0, y0) = (x0.saturating_sub(PAD), y0.saturating_sub(PAD));
    canvas.crop(x0, y0, x1 + PAD - x0, y1 + PAD - y0)
}
