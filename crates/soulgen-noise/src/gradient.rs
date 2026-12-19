//! Gradient noise in 2D and 3D: smooth random values in `[-1, 1]` with features about one unit
//! apart and value 0 at integer points. Each integer point gets a hashed gradient; the value
//! blends the corners of the unit cell around the input with a quintic fade (Perlin's improved
//! noise, Perlin 2002), so value and slope are continuous.
//!
//! Callers scale the input (`x * frequency`); fractal sums are in [`crate::fractal`].

use crate::hash::{PRIME_X, PRIME_Y, PRIME_Z, lattice, mix64};

/// Scales 2D noise to `[-1, 1]`: with unit gradients its extremes are `±√½`.
const SCALE_2D: f64 = std::f64::consts::SQRT_2;
/// Scales 3D noise to about `[-1, 1]`: the edge gradients reach 1 in the cell centre.
const SCALE_3D: f64 = 1.0;

/// cos and sin of 11.25°, 33.75°, 56.25° and 78.75°.
const C0: f64 = 0.980_785_280_403_230_4;
const C1: f64 = 0.831_469_612_302_545_2;
const C2: f64 = 0.555_570_233_019_602_2;
const C3: f64 = 0.195_090_322_016_128_3;

/// 16 unit gradients 22.5° apart, none along an axis (axis gradients show as a grid).
const GRADIENTS_2D: [[f64; 2]; 16] = [
    [C0, C3],
    [C1, C2],
    [C2, C1],
    [C3, C0],
    [-C3, C0],
    [-C2, C1],
    [-C1, C2],
    [-C0, C3],
    [-C0, -C3],
    [-C1, -C2],
    [-C2, -C1],
    [-C3, -C0],
    [C3, -C0],
    [C2, -C1],
    [C1, -C2],
    [C0, -C3],
];

/// The 12 cube edge directions, four repeated to fill 16 entries (Perlin 2002).
const GRADIENTS_3D: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
];

/// Gradient noise at `(x, z)`, in `[-1, 1]`.
#[inline]
pub fn gradient2(seed: u64, x: f64, z: f64) -> f64 {
    let (ix, fx) = split(x);
    let (iz, fz) = split(z);
    let hx0 = seed ^ lattice(ix, PRIME_X);
    let hx1 = seed ^ lattice(ix, PRIME_X).wrapping_add(PRIME_X);
    let hz0 = lattice(iz, PRIME_Z);
    let hz1 = hz0.wrapping_add(PRIME_Z);

    let g00 = dot2(hx0 ^ hz0, fx, fz);
    let g10 = dot2(hx1 ^ hz0, fx - 1.0, fz);
    let g01 = dot2(hx0 ^ hz1, fx, fz - 1.0);
    let g11 = dot2(hx1 ^ hz1, fx - 1.0, fz - 1.0);

    let u = fade(fx);
    let v = fade(fz);
    let n = lerp(v, lerp(u, g00, g10), lerp(u, g01, g11));
    (n * SCALE_2D).clamp(-1.0, 1.0)
}

/// Gradient noise at `(x, y, z)`, in `[-1, 1]`.
#[inline]
pub fn gradient3(seed: u64, x: f64, y: f64, z: f64) -> f64 {
    let (ix, fx) = split(x);
    let (iy, fy) = split(y);
    let (iz, fz) = split(z);
    let hx0 = seed ^ lattice(ix, PRIME_X);
    let hx1 = seed ^ lattice(ix, PRIME_X).wrapping_add(PRIME_X);
    let hy0 = lattice(iy, PRIME_Y);
    let hy1 = hy0.wrapping_add(PRIME_Y);
    let hz0 = lattice(iz, PRIME_Z);
    let hz1 = hz0.wrapping_add(PRIME_Z);
    let (gx, gy, gz) = (fx - 1.0, fy - 1.0, fz - 1.0);

    let g000 = dot3(hx0 ^ hy0 ^ hz0, fx, fy, fz);
    let g100 = dot3(hx1 ^ hy0 ^ hz0, gx, fy, fz);
    let g010 = dot3(hx0 ^ hy1 ^ hz0, fx, gy, fz);
    let g110 = dot3(hx1 ^ hy1 ^ hz0, gx, gy, fz);
    let g001 = dot3(hx0 ^ hy0 ^ hz1, fx, fy, gz);
    let g101 = dot3(hx1 ^ hy0 ^ hz1, gx, fy, gz);
    let g011 = dot3(hx0 ^ hy1 ^ hz1, fx, gy, gz);
    let g111 = dot3(hx1 ^ hy1 ^ hz1, gx, gy, gz);

    let u = fade(fx);
    let v = fade(fy);
    let w = fade(fz);
    let z0 = lerp(v, lerp(u, g000, g100), lerp(u, g010, g110));
    let z1 = lerp(v, lerp(u, g001, g101), lerp(u, g011, g111));
    (lerp(w, z0, z1) * SCALE_3D).clamp(-1.0, 1.0)
}

/// The integer below `v` and the distance to it, in `[0, 1]` (1 only by rounding, for tiny
/// negative `v`, as with `floor`). Far outside `i32` the integer
/// saturates (the world is far inside it after any useful frequency).
///
/// Not `f64::floor`: without SSE4.1 (the `x86_64` baseline) that is a library call, and this
/// runs twice or three times per noise sample.
#[inline(always)]
pub(crate) fn split(v: f64) -> (i32, f64) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "saturating on purpose: inputs are block coordinates times a frequency"
    )]
    let toward_zero = v as i32;
    let i = if f64::from(toward_zero) > v {
        toward_zero.saturating_sub(1)
    } else {
        toward_zero
    };
    (i, v - f64::from(i))
}

/// The index 0..16 from the top four bits of a mixed lattice hash.
#[inline(always)]
pub(crate) fn index16(h: u64) -> usize {
    (mix64(h) >> 60) as usize
}

#[inline(always)]
fn dot2(h: u64, dx: f64, dz: f64) -> f64 {
    let [gx, gz] = GRADIENTS_2D[index16(h)];
    gx * dx + gz * dz
}

#[inline(always)]
fn dot3(h: u64, dx: f64, dy: f64, dz: f64) -> f64 {
    let [gx, gy, gz] = GRADIENTS_3D[index16(h)];
    gx * dx + gy * dy + gz * dz
}

/// `6t⁵ − 15t⁴ + 10t³`: zero first and second derivative at 0 and 1.
#[inline(always)]
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline(always)]
fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_at_integer_points() {
        for (x, z) in [(0, 0), (-3, 7), (1000, -1000)] {
            assert_eq!(gradient2(9, f64::from(x), f64::from(z)), 0.0);
            assert_eq!(gradient3(9, f64::from(x), 1.0, f64::from(z)), 0.0);
        }
    }

    #[test]
    fn stays_in_range_and_uses_it() {
        let (mut min2, mut max2, mut min3, mut max3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for i in 0..200_000 {
            let x = f64::from(i % 500) * 0.173 - 40.0;
            let z = f64::from(i / 500) * 0.219 - 40.0;
            let a = gradient2(5, x, z);
            let b = gradient3(5, x, z * 0.5, z);
            min2 = min2.min(a);
            max2 = max2.max(a);
            min3 = min3.min(b);
            max3 = max3.max(b);
        }
        assert!(min2 >= -1.0 && max2 <= 1.0 && min3 >= -1.0 && max3 <= 1.0);
        assert!(min2 < -0.7 && max2 > 0.7, "2D range {min2}..{max2}");
        assert!(min3 < -0.6 && max3 > 0.6, "3D range {min3}..{max3}");
    }

    #[test]
    fn is_continuous_across_cells() {
        let e = 1e-7;
        for i in -20..20 {
            let x = f64::from(i);
            assert!((gradient2(3, x - e, 0.4) - gradient2(3, x + e, 0.4)).abs() < 1e-5);
            assert!((gradient3(3, 0.3, x - e, 0.4) - gradient3(3, 0.3, x + e, 0.4)).abs() < 1e-5);
        }
    }

    #[test]
    fn depends_on_the_seed() {
        assert_ne!(gradient2(1, 0.3, 0.6), gradient2(2, 0.3, 0.6));
        assert_ne!(gradient3(1, 0.3, 0.6, 0.45), gradient3(2, 0.3, 0.6, 0.45));
    }

    #[test]
    fn split_matches_floor() {
        for v in [
            -2.5,
            -2.0,
            -1e-9,
            -0.0,
            0.0,
            0.3,
            1.0,
            7.999_999,
            -1e6 - 0.5,
            3.0e7 + 0.25,
        ] {
            let (i, f) = split(v);
            assert_eq!(f64::from(i), v.floor(), "{v}");
            assert!((0.0..=1.0).contains(&f), "{v}");
        }
    }

    #[test]
    fn handles_any_input() {
        for v in [f64::NAN, f64::INFINITY, -1e300, 3.0e7] {
            assert!(gradient2(1, v, v).abs() <= 1.0 || gradient2(1, v, v).is_nan());
            let _ = gradient3(1, v, v, v);
        }
    }
}
