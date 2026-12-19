//! Top-down maps: the surface with shaded relief and water depth, the biomes with a legend and
//! the terrain height with contour lines. One pass over the world feeds all three.

use std::path::Path;

use soulgen_anvil::SECTION_BLOCKS;

use crate::biome;
use crate::canvas::{BACKGROUND, Canvas, INK, text_height, text_width};
use crate::column::{Column, scan_chunk};
use crate::material::{Rgb, as_f32, mix, scale, to_u8};
use crate::world::{Area, Id, Loader, Registry, Resolver, World, parallel};

/// Which maps to draw.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Which {
    pub(crate) surface: bool,
    pub(crate) biomes: bool,
    pub(crate) height: bool,
}

/// One pixel: the average of `scale × scale` columns.
#[derive(Debug, Clone, Copy, Default)]
struct Pixel {
    color: Rgb,
    ground: f32,
    terrain: f32,
    water: f32,
    biome: Id,
    filled: bool,
}

/// The pixels of the whole map.
#[derive(Debug)]
struct Grid {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
}

impl Grid {
    fn at(&self, x: usize, y: usize) -> &Pixel {
        &self.pixels[y * self.width + x]
    }

    /// Brightness from the slope of `height` (light from the north-west).
    fn relief(
        &self,
        x: usize,
        y: usize,
        blocks_per_pixel: u32,
        height: impl Fn(&Pixel) -> f32,
    ) -> f32 {
        let here = height(self.at(x, y));
        let sample = |xx: usize, yy: usize| {
            let p = self.at(xx, yy);
            if p.filled { height(p) } else { here }
        };
        let dx = sample((x + 1).min(self.width - 1), y) - sample(x.saturating_sub(1), y);
        let dz = sample(x, (y + 1).min(self.height - 1)) - sample(x, y.saturating_sub(1));
        let slope = (dx + dz) / (2.0 * as_f32(blocks_per_pixel.cast_signed()));
        (1.0 + 0.35 * slope).clamp(0.5, 1.45)
    }
}

/// Columns summed up for one pixel.
#[derive(Debug, Clone, Copy, Default)]
struct Sum {
    color: [f32; 3],
    ground: f32,
    terrain: f32,
    water: f32,
    count: u32,
    biome: Id,
}

impl Sum {
    fn add(&mut self, c: &Column) {
        if self.count == 0 {
            self.biome = c.biome;
        }
        for (s, v) in self.color.iter_mut().zip(c.color) {
            *s += f32::from(v);
        }
        self.ground += as_f32(c.ground);
        self.terrain += as_f32(c.terrain);
        self.water += c.water;
        self.count += 1;
    }

    fn pixel(&self) -> Pixel {
        if self.count == 0 {
            return Pixel::default();
        }
        let n = as_f32(self.count.cast_signed());
        Pixel {
            color: self.color.map(|c| to_u8(c / n)),
            ground: self.ground / n,
            terrain: self.terrain / n,
            water: self.water / n,
            biome: self.biome,
            filled: true,
        }
    }
}

/// Pixels per side of the square tiles the work is split into.
fn tile_pixels(blocks_per_pixel: u32) -> usize {
    (512 / blocks_per_pixel).max(16) as usize
}

/// Renders the chosen maps of `area` at `blocks_per_pixel` into `out_dir`.
pub(crate) fn render(
    world: &World,
    area: Area,
    blocks_per_pixel: u32,
    threads: usize,
    which: Which,
    out_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let registry = Registry::default();
    let grid = scan(world, area, blocks_per_pixel, threads, &registry);
    let footer = format!(
        "X {}..{}  Z {}..{}  1 PX = {} BLOCK{}",
        area.x0,
        area.x1(),
        area.z0,
        area.z1(),
        blocks_per_pixel,
        if blocks_per_pixel == 1 { "" } else { "S" }
    );
    std::fs::create_dir_all(out_dir)?;
    if which.surface {
        let map = surface(&grid, blocks_per_pixel);
        with_footer(&map, &footer).save(&out_dir.join("surface.png"))?;
    }
    if which.biomes {
        let map = biomes(&grid, blocks_per_pixel, &registry.biomes());
        with_footer(&map, &footer).save(&out_dir.join("biomes.png"))?;
    }
    if which.height {
        let map = height(&grid, blocks_per_pixel);
        with_footer(&map, &footer).save(&out_dir.join("height.png"))?;
    }
    Ok(())
}

/// Reads every chunk of the area once, in parallel tiles, into the pixel grid.
fn scan(
    world: &World,
    area: Area,
    blocks_per_pixel: u32,
    threads: usize,
    registry: &Registry,
) -> Grid {
    let s = blocks_per_pixel as usize;
    let (width, height) = (
        (area.width as usize).div_ceil(s),
        (area.depth as usize).div_ceil(s),
    );
    let tile = tile_pixels(blocks_per_pixel);
    let (tiles_x, tiles_z) = (width.div_ceil(tile), height.div_ceil(tile));
    let mut grid = Grid {
        width,
        height,
        pixels: vec![Pixel::default(); width * height],
    };
    let init = || {
        (
            Loader::default(),
            Resolver::new(registry),
            Box::new([0; SECTION_BLOCKS]),
        )
    };
    let work = |(loader, resolver, ids): &mut (Loader, Resolver<'_>, Box<[Id; SECTION_BLOCKS]>),
                job: usize| {
        let (tx, tz) = (job % tiles_x, job / tiles_x);
        let (px0, pz0) = (tx * tile, tz * tile);
        let (pw, ph) = (tile.min(width - px0), tile.min(height - pz0));
        // Block area of the tile, clipped to the requested area.
        let bx0 = area.x0 + i32::try_from(px0 * s).unwrap_or(i32::MAX);
        let bz0 = area.z0 + i32::try_from(pz0 * s).unwrap_or(i32::MAX);
        let bx1 = (bx0 + i32::try_from(pw * s).unwrap_or(i32::MAX)).min(area.x1());
        let bz1 = (bz0 + i32::try_from(ph * s).unwrap_or(i32::MAX)).min(area.z1());
        let tile_area = Area {
            x0: bx0,
            z0: bz0,
            width: (bx1 - bx0).cast_unsigned(),
            depth: (bz1 - bz0).cast_unsigned(),
        };
        let mut sums = vec![Sum::default(); pw * ph];
        for (cx, cz) in tile_area.chunks() {
            let Some(chunk) = loader.chunk(world, cx, cz) else {
                continue;
            };
            scan_chunk(&chunk, resolver, ids, |lx, lz, column| {
                let (bx, bz) = (cx * 16 + i32::from(lx), cz * 16 + i32::from(lz));
                if bx < bx0 || bx >= bx1 || bz < bz0 || bz >= bz1 {
                    return;
                }
                let px = (bx - bx0).cast_unsigned() as usize / s;
                let pz = (bz - bz0).cast_unsigned() as usize / s;
                sums[pz * pw + px].add(&column);
            });
        }
        (
            px0,
            pz0,
            pw,
            sums.iter().map(Sum::pixel).collect::<Vec<_>>(),
        )
    };
    parallel(
        tiles_x * tiles_z,
        threads,
        init,
        work,
        |_, (px0, pz0, pw, pixels)| {
            for (row, chunk) in pixels.chunks(pw).enumerate() {
                let start = (pz0 + row) * width + px0;
                grid.pixels[start..start + pw].copy_from_slice(chunk);
            }
        },
    );
    grid
}

fn surface(grid: &Grid, s: u32) -> Canvas {
    let mut canvas = Canvas::new(grid.width, grid.height, BACKGROUND);
    for y in 0..grid.height {
        for x in 0..grid.width {
            let p = grid.at(x, y);
            if p.filled {
                // Relief of the ground, fading under deep water.
                let shade = grid.relief(x, y, s, |p| p.ground);
                let shade = shade + (1.0 - shade) * p.water * 0.7;
                canvas.set(x, y, scale(p.color, shade));
            }
        }
    }
    canvas
}

fn biomes(grid: &Grid, s: u32, names: &[String]) -> Canvas {
    let mut map = Canvas::new(grid.width, grid.height, BACKGROUND);
    let mut counts = vec![0u64; names.len()];
    for y in 0..grid.height {
        for x in 0..grid.width {
            let p = grid.at(x, y);
            if p.filled {
                counts[usize::from(p.biome)] += 1;
                let shade = 1.0 + (grid.relief(x, y, s, |p| p.terrain) - 1.0) * 0.5;
                map.set(
                    x,
                    y,
                    scale(biome::colors(&names[usize::from(p.biome)]).map, shade),
                );
            }
        }
    }
    let total: u64 = counts.iter().sum::<u64>().max(1);
    let mut entries: Vec<(String, Rgb, u64)> = names
        .iter()
        .zip(&counts)
        .filter(|(_, c)| **c > 0)
        .map(|(n, c)| {
            (
                n.strip_prefix("minecraft:").unwrap_or(n).to_owned(),
                biome::colors(n).map,
                *c,
            )
        })
        .collect();
    entries.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let rows: Vec<(Rgb, String)> = entries
        .into_iter()
        .map(|(name, color, count)| {
            let percent = share(count, total) * 100.0;
            (color, format!("{name} {percent:.1}%"))
        })
        .collect();
    with_legend(&map, &rows)
}

/// Height colours: blues below sea level, greens, browns and white above.
const RAMP: [(f32, Rgb); 12] = [
    (-64.0, [10, 18, 56]),
    (0.0, [22, 52, 124]),
    (45.0, [52, 112, 184]),
    (62.0, [128, 186, 224]),
    (63.0, [62, 132, 62]),
    (80.0, [112, 170, 82]),
    (100.0, [190, 190, 112]),
    (130.0, [172, 132, 82]),
    (170.0, [132, 112, 102]),
    (210.0, [182, 182, 182]),
    (260.0, [255, 255, 255]),
    (320.0, [255, 255, 255]),
];

pub(crate) fn ramp(h: f32) -> Rgb {
    let i = RAMP
        .iter()
        .position(|(y, _)| *y > h)
        .unwrap_or(RAMP.len() - 1)
        .max(1);
    let ((y0, c0), (y1, c1)) = (RAMP[i - 1], RAMP[i]);
    mix(c0, c1, (h - y0) / (y1 - y0))
}

fn height(grid: &Grid, s: u32) -> Canvas {
    let mut map = Canvas::new(grid.width, grid.height, BACKGROUND);
    // Contours every `minor` blocks, every fourth one stronger; wider when zoomed out.
    let minor = if s >= 4 { 16.0 } else { 8.0 };
    let band = |h: f32| contour_band(h, minor);
    for y in 0..grid.height {
        for x in 0..grid.width {
            let p = grid.at(x, y);
            if !p.filled {
                continue;
            }
            let shade = 1.0 + (grid.relief(x, y, s, |p| p.terrain) - 1.0) * 0.6;
            let mut c = scale(ramp(p.terrain), shade);
            let here = band(p.terrain);
            let next = [(x + 1, y), (x, y + 1)]
                .into_iter()
                .filter(|&(xx, yy)| xx < grid.width && yy < grid.height && grid.at(xx, yy).filled)
                .map(|(xx, yy)| band(grid.at(xx, yy).terrain))
                .find(|b| *b != here);
            if let Some(other) = next {
                let major = here.max(other).rem_euclid(4) == 0;
                c = scale(c, if major { 0.5 } else { 0.78 });
            }
            map.set(x, y, c);
        }
    }
    let rows: Vec<(Rgb, String)> = (-2..=10)
        .rev()
        .map(|i| i * 32)
        .map(|h| (ramp(as_f32(h) + 0.5), format!("Y {h}")))
        .collect();
    with_legend(&map, &rows)
}

/// The number of the contour band of height `h`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "heights stay within the world's -64..320"
)]
pub(crate) fn contour_band(h: f32, minor: f32) -> i32 {
    (h / minor).floor() as i32
}

/// `part / total` of pixel counts.
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel counts stay far below 2^52"
)]
pub(crate) fn share(part: u64, total: u64) -> f64 {
    part as f64 / total as f64
}

/// The map with a legend of colour swatches and labels to its right.
pub(crate) fn with_legend(map: &Canvas, rows: &[(Rgb, String)]) -> Canvas {
    const SIZE: usize = 2;
    const ROW: usize = 22;
    const PAD: usize = 12;
    let label = rows
        .iter()
        .map(|(_, t)| text_width(t, SIZE))
        .max()
        .unwrap_or(0);
    let legend_w = PAD + 16 + 8 + label + PAD;
    let height = map.height.max(PAD * 2 + rows.len() * ROW);
    let mut out = Canvas::new(map.width + legend_w, height, BACKGROUND);
    out.paste(map, 0, 0);
    for (i, (color, text)) in rows.iter().enumerate() {
        let y = PAD + i * ROW;
        out.fill_rect(map.width + PAD, y, 16, 16, *color);
        out.text(
            map.width + PAD + 24,
            y + (16 - text_height(SIZE)) / 2,
            text,
            SIZE,
            INK,
        );
    }
    out
}

/// The picture with a line of text under it.
pub(crate) fn with_footer(map: &Canvas, text: &str) -> Canvas {
    const SIZE: usize = 2;
    let bar = text_height(SIZE) + 12;
    let mut out = Canvas::new(
        map.width.max(text_width(text, SIZE) + 12),
        map.height + bar,
        BACKGROUND,
    );
    out.paste(map, 0, 0);
    out.text(6, map.height + 6, text, SIZE, INK);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_is_blue_below_and_green_above_sea_level() {
        let [r, g, b] = ramp(30.0);
        assert!(b > r && b > g);
        let [r, g, b] = ramp(70.0);
        assert!(g > r && g > b);
    }

    #[test]
    fn sum_of_one_column_is_that_column() {
        let mut sum = Sum::default();
        sum.add(&Column {
            color: [10, 20, 30],
            ground: 70,
            terrain: 64,
            water: 0.0,
            biome: 3,
        });
        let p = sum.pixel();
        assert_eq!(
            (p.color, p.ground, p.terrain, p.biome, p.filled),
            ([10, 20, 30], 70.0, 64.0, 3, true)
        );
    }
}
