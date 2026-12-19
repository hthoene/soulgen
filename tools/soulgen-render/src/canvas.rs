//! An RGB picture in memory with the few drawing operations the views need, and PNG output.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use crate::font;
use crate::material::{Rgb, mix};

/// Background of empty space (ungenerated chunks, margins).
pub(crate) const BACKGROUND: Rgb = [32, 36, 42];
/// Colour of labels.
pub(crate) const INK: Rgb = [226, 230, 236];

#[derive(Debug, Clone)]
pub(crate) struct Canvas {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pixels: Vec<Rgb>,
}

impl Canvas {
    pub(crate) fn new(width: usize, height: usize, fill: Rgb) -> Self {
        Self {
            width,
            height,
            pixels: vec![fill; width * height],
        }
    }

    pub(crate) fn set(&mut self, x: usize, y: usize, c: Rgb) {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x] = c;
        }
    }

    pub(crate) fn get(&self, x: usize, y: usize) -> Rgb {
        self.pixels[y * self.width + x]
    }

    /// Blends `c` over the pixel with opacity `alpha` (0..=1).
    pub(crate) fn blend(&mut self, x: usize, y: usize, c: Rgb, alpha: f32) {
        if x < self.width && y < self.height {
            let p = &mut self.pixels[y * self.width + x];
            *p = mix(*p, c, alpha);
        }
    }

    pub(crate) fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, c: Rgb) {
        for yy in y..(y + h).min(self.height) {
            for xx in x..(x + w).min(self.width) {
                self.pixels[yy * self.width + xx] = c;
            }
        }
    }

    /// Copies `other` with its top left corner at `x`, `y`.
    pub(crate) fn paste(&mut self, other: &Canvas, x: usize, y: usize) {
        for yy in 0..other.height {
            for xx in 0..other.width {
                self.set(x + xx, y + yy, other.get(xx, yy));
            }
        }
    }

    /// Draws text in the built-in font, `size` pixels per font pixel; returns its width.
    pub(crate) fn text(&mut self, x: usize, y: usize, text: &str, size: usize, c: Rgb) -> usize {
        let mut cx = x;
        for ch in text.chars() {
            let rows = font::glyph(ch);
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..font::WIDTH {
                    if bits & (1 << (font::WIDTH - 1 - col)) != 0 {
                        self.fill_rect(cx + col * size, y + row * size, size, size, c);
                    }
                }
            }
            cx += font::ADVANCE * size;
        }
        cx - x
    }

    /// The part `x..x + w`, `y..y + h` (clipped to the canvas).
    pub(crate) fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Canvas {
        let (w, h) = (
            w.min(self.width.saturating_sub(x)),
            h.min(self.height.saturating_sub(y)),
        );
        let mut out = Canvas::new(w, h, BACKGROUND);
        for yy in 0..h {
            let start = (y + yy) * self.width + x;
            out.pixels[yy * w..(yy + 1) * w].copy_from_slice(&self.pixels[start..start + w]);
        }
        out
    }

    pub(crate) fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(
            file,
            u32::try_from(self.width)?,
            u32::try_from(self.height)?,
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(self.pixels.as_flattened())?;
        writer.finish()?;
        Ok(())
    }
}

/// Text width in pixels at `size`.
pub(crate) fn text_width(text: &str, size: usize) -> usize {
    text.chars().count() * font::ADVANCE * size
}

/// Text height in pixels at `size`.
pub(crate) fn text_height(size: usize) -> usize {
    font::HEIGHT * size
}
