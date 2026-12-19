//! Fractal sums of gradient noise: octaves of rising frequency and falling amplitude, as
//! fractional Brownian motion (rolling hills, coastlines) and ridged multifractal (mountain
//! ridges; Musgrave, "Texturing and Modeling", 2003).
//!
//! A [`Fractal`] precomputes its per-octave seeds, frequencies and amplitudes once, so a sample
//! is a plain loop over fixed-size arrays: no allocation, shared read-only by every thread.

use crate::gradient::{gradient2, gradient3};
use crate::hash::{PRIME_Y, mix64, unit};

/// The most octaves a fractal sums; more add detail below a block at any useful frequency.
pub const MAX_OCTAVES: usize = 12;

/// How strongly an octave's ridges damp the next one in [`Fractal::ridged2`]: higher values
/// leave detail only on the crests.
const RIDGE_WEIGHT: f64 = 2.0;

/// The shape of a fractal sum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FractalParams {
    /// Octaves summed, `1..=MAX_OCTAVES` (other values are clamped).
    pub octaves: u8,
    /// Frequency of the first octave, in cycles per block (`1 / 256` gives features about 256
    /// blocks apart).
    pub frequency: f64,
    /// Frequency factor from one octave to the next, usually 2.
    pub lacunarity: f64,
    /// Amplitude factor from one octave to the next, usually 0.5: lower is smoother.
    pub gain: f64,
}

impl Default for FractalParams {
    fn default() -> Self {
        Self {
            octaves: 4,
            frequency: 1.0 / 256.0,
            lacunarity: 2.0,
            gain: 0.5,
        }
    }
}

/// A fractal sum of gradient noise, ready to sample. Built once per world, shared read-only.
#[derive(Debug, Clone, PartialEq)]
pub struct Fractal {
    octaves: usize,
    seeds: [u64; MAX_OCTAVES],
    frequencies: [f64; MAX_OCTAVES],
    /// Normalised: they sum to 1, so a sum stays in the range of one octave.
    amplitudes: [f64; MAX_OCTAVES],
    /// A fractional shift per octave: without it every octave is 0 at the origin.
    offsets: [f64; MAX_OCTAVES],
}

impl Fractal {
    /// A fractal of `params` drawing from `seed`.
    pub fn new(seed: u64, params: FractalParams) -> Self {
        let octaves = usize::from(params.octaves).clamp(1, MAX_OCTAVES);
        let mut fractal = Self {
            octaves,
            seeds: [0; MAX_OCTAVES],
            frequencies: [0.0; MAX_OCTAVES],
            amplitudes: [0.0; MAX_OCTAVES],
            offsets: [0.0; MAX_OCTAVES],
        };
        let (mut frequency, mut amplitude, mut total) = (params.frequency, 1.0, 0.0);
        let mut octave_seed = seed;
        for i in 0..octaves {
            octave_seed = mix64(octave_seed.wrapping_add(PRIME_Y));
            fractal.seeds[i] = octave_seed;
            fractal.offsets[i] = unit(mix64(octave_seed));
            fractal.frequencies[i] = frequency;
            fractal.amplitudes[i] = amplitude;
            total += amplitude;
            frequency *= params.lacunarity;
            amplitude *= params.gain;
        }
        if total > 0.0 {
            for a in &mut fractal.amplitudes[..octaves] {
                *a /= total;
            }
        }
        fractal
    }

    /// The number of octaves.
    pub fn octaves(&self) -> usize {
        self.octaves
    }

    /// Fractional Brownian motion at `(x, z)` (blocks), in `[-1, 1]`.
    #[inline]
    pub fn sample2(&self, x: f64, z: f64) -> f64 {
        let mut sum = 0.0;
        for i in 0..self.octaves {
            let (f, o) = (self.frequencies[i], self.offsets[i]);
            sum += self.amplitudes[i] * gradient2(self.seeds[i], x * f + o, z * f + o);
        }
        sum
    }

    /// Fractional Brownian motion at `(x, y, z)` (blocks), in `[-1, 1]`.
    #[inline]
    pub fn sample3(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut sum = 0.0;
        for i in 0..self.octaves {
            let (f, o) = (self.frequencies[i], self.offsets[i]);
            sum += self.amplitudes[i] * gradient3(self.seeds[i], x * f + o, y * f + o, z * f + o);
        }
        sum
    }

    /// Ridged multifractal at `(x, z)`, in `[0, 1]`: 1 on sharp crests, falling off into wide
    /// valleys; each octave's detail is damped where the previous octave is low.
    #[inline]
    pub fn ridged2(&self, x: f64, z: f64) -> f64 {
        let (mut sum, mut weight) = (0.0, 1.0);
        for i in 0..self.octaves {
            let (f, o) = (self.frequencies[i], self.offsets[i]);
            let ridge = ridge(gradient2(self.seeds[i], x * f + o, z * f + o)) * weight;
            weight = (ridge * RIDGE_WEIGHT).clamp(0.0, 1.0);
            sum += self.amplitudes[i] * ridge;
        }
        sum
    }

    /// Ridged multifractal at `(x, y, z)`, in `[0, 1]`; see [`Fractal::ridged2`].
    #[inline]
    pub fn ridged3(&self, x: f64, y: f64, z: f64) -> f64 {
        let (mut sum, mut weight) = (0.0, 1.0);
        for i in 0..self.octaves {
            let (f, o) = (self.frequencies[i], self.offsets[i]);
            let n = gradient3(self.seeds[i], x * f + o, y * f + o, z * f + o);
            let ridge = ridge(n) * weight;
            weight = (ridge * RIDGE_WEIGHT).clamp(0.0, 1.0);
            sum += self.amplitudes[i] * ridge;
        }
        sum
    }
}

/// `(1 − |n|)²`: a sharp crest where the noise crosses 0.
#[inline(always)]
fn ridge(n: f64) -> f64 {
    let r = 1.0 - n.abs();
    r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(octaves: u8) -> FractalParams {
        FractalParams {
            octaves,
            frequency: 1.0 / 64.0,
            ..FractalParams::default()
        }
    }

    #[test]
    fn sums_stay_in_range() {
        let f = Fractal::new(11, params(6));
        for i in 0..20_000 {
            let x = f64::from(i % 200) * 3.7;
            let z = f64::from(i / 200) * 5.3 - 300.0;
            assert!(f.sample2(x, z).abs() <= 1.0);
            assert!(f.sample3(x, z, x - z).abs() <= 1.0);
            assert!((0.0..=1.0).contains(&f.ridged2(x, z)));
            assert!((0.0..=1.0).contains(&f.ridged3(x, z, x)));
        }
    }

    #[test]
    fn octaves_are_clamped_and_amplitudes_normalised() {
        assert_eq!(Fractal::new(1, params(0)).octaves(), 1);
        assert_eq!(Fractal::new(1, params(200)).octaves(), MAX_OCTAVES);
        let f = Fractal::new(1, params(5));
        let total: f64 = f.amplitudes.iter().sum();
        assert!((total - 1.0).abs() < 1e-12);
    }

    #[test]
    fn not_zero_at_the_origin() {
        let f = Fractal::new(3, params(4));
        assert_ne!(f.sample2(0.0, 0.0), 0.0);
    }

    #[test]
    fn octaves_differ() {
        let f = Fractal::new(3, params(4));
        assert_ne!(f.seeds[0], f.seeds[1]);
        assert_ne!(f.offsets[0], f.offsets[1]);
    }
}
