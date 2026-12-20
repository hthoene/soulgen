//! Plan-view slices: one block layer of the grid seen from above, cave air coloured by how
//! open it is, rock in its block colours, water and lava.

use std::path::Path;

use rustc_hash::FxHashMap;

use super::grid::{AIR, CLASS, Grid, LAVA, OPEN, OPEN_SHIFT, SKY, WATER};
use super::measure::OPENNESS;
use crate::canvas::{BACKGROUND, Canvas};
use crate::maps::{with_footer, with_legend};
use crate::material::{self, Rgb, scale};

/// Cave air by openness class, narrow to hall.
const OPEN_COLORS: [Rgb; 5] = [
    [58, 16, 82],
    [62, 74, 137],
    [38, 130, 142],
    [92, 200, 99],
    [250, 225, 50],
];
const SKY_AIR: Rgb = [176, 204, 236];
const WATER_COLOR: Rgb = [40, 92, 222];
const LAVA_COLOR: Rgb = [255, 112, 10];

/// Renders the layer at block y `y` (its block ids `ids`, `u16::MAX` where not loaded).
pub(crate) fn render(
    g: &Grid,
    y: i32,
    ids: &[u16],
    names: &[String],
    caption: &str,
    out: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let layer = usize::try_from(y - g.ymin)?;
    let step = g.w.max(g.d).div_ceil(2048).max(1);
    let (pw, pd) = (g.w.div_ceil(step), g.d.div_ceil(step));
    let mut canvas = Canvas::new(pw, pd, BACKGROUND);
    let mut colors: FxHashMap<u16, Rgb> = FxHashMap::default();
    for pz in 0..pd {
        for px in 0..pw {
            let (x, z) = (px * step, pz * step);
            let id = ids[z * g.w + x];
            if id == u16::MAX {
                continue;
            }
            let cell = g.cells[g.idx(x, layer, z)];
            let below = cell & SKY == 0;
            let c = match cell & CLASS {
                AIR if below => {
                    let k = usize::from((cell & OPEN) >> OPEN_SHIFT).clamp(1, 5);
                    OPEN_COLORS[k - 1]
                }
                AIR => SKY_AIR,
                WATER => WATER_COLOR,
                LAVA => LAVA_COLOR,
                _ => {
                    let rock = *colors.entry(id).or_insert_with(|| {
                        let name = names.get(usize::from(id)).map_or("", String::as_str);
                        material::material(name).top
                    });
                    if below { scale(rock, 0.62) } else { rock }
                }
            };
            canvas.set(px, pz, c);
        }
    }
    let mut legend: Vec<(Rgb, String)> = OPENNESS
        .iter()
        .zip(OPEN_COLORS)
        .map(|(name, c)| (c, format!("cave air: {name}")))
        .collect();
    legend.extend([
        (WATER_COLOR, "water".to_owned()),
        (LAVA_COLOR, "lava".to_owned()),
        (SKY_AIR, "above ground".to_owned()),
        (
            scale([125, 125, 125], 0.62),
            "rock (block colours)".to_owned(),
        ),
    ]);
    with_footer(&with_legend(&canvas, &legend), caption).save(out)
}
