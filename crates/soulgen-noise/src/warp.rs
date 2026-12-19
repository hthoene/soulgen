//! Domain warping: sampling a field at a position moved by fractal noise bends straight and
//! round shapes into natural ones (twisting coasts, folded ridges; Quilez, "Domain warping").

use crate::fractal::{Fractal, FractalParams};
use crate::hash::{PRIME_X, PRIME_Y, PRIME_Z, mix64};

/// A smooth displacement of positions, in blocks. Built once per world, shared read-only.
#[derive(Debug, Clone, PartialEq)]
pub struct Warp {
    dx: Fractal,
    dy: Fractal,
    dz: Fractal,
    amplitude: f64,
}

impl Warp {
    /// A warp moving positions by up to `amplitude` blocks per axis, along fractal noise of
    /// `params`.
    pub fn new(seed: u64, params: FractalParams, amplitude: f64) -> Self {
        Self {
            dx: Fractal::new(mix64(seed ^ PRIME_X), params),
            dy: Fractal::new(mix64(seed ^ PRIME_Y), params),
            dz: Fractal::new(mix64(seed ^ PRIME_Z), params),
            amplitude,
        }
    }

    /// The largest displacement per axis, in blocks.
    pub fn amplitude(&self) -> f64 {
        self.amplitude
    }

    /// `(x, z)` moved by the warp.
    #[inline]
    pub fn warp2(&self, x: f64, z: f64) -> (f64, f64) {
        (
            x + self.amplitude * self.dx.sample2(x, z),
            z + self.amplitude * self.dz.sample2(x, z),
        )
    }

    /// `(x, y, z)` moved by the warp.
    #[inline]
    pub fn warp3(&self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        (
            x + self.amplitude * self.dx.sample3(x, y, z),
            y + self.amplitude * self.dy.sample3(x, y, z),
            z + self.amplitude * self.dz.sample3(x, y, z),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_by_at_most_the_amplitude() {
        let w = Warp::new(4, FractalParams::default(), 40.0);
        let mut moved = 0.0_f64;
        for i in 0..5_000 {
            let (x, z) = (f64::from(i) * 7.1, f64::from(i) * -3.3);
            let (wx, wz) = w.warp2(x, z);
            let (ax, ay, az) = w.warp3(x, 64.0, z);
            assert!((wx - x).abs() <= 40.0 && (wz - z).abs() <= 40.0);
            assert!((ax - x).abs() <= 40.0 && (ay - 64.0).abs() <= 40.0 && (az - z).abs() <= 40.0);
            moved = moved.max((wx - x).abs());
        }
        assert!(moved > 10.0);
    }

    #[test]
    fn axes_move_independently() {
        let w = Warp::new(4, FractalParams::default(), 40.0);
        let (wx, wz) = w.warp2(100.5, 100.5);
        assert_ne!(wx - 100.5, wz - 100.5);
    }
}
