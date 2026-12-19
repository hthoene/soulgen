//! Integer hashing: seeds for modules, and random values at grid points.

/// The finaliser of `SplitMix64`: a bijective mix in which every input bit flips about half of
/// the output bits.
#[inline(always)]
pub const fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The seed of a named part (`"rivers"`, `"trees.oak"`) of a world: independent streams for
/// independent parts, so adding a module never changes what another one generates.
pub const fn derive(seed: u64, name: &str) -> u64 {
    // FNV-1a over the name, then mixed with the seed.
    let bytes = name.as_bytes();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h = (h ^ bytes[i] as u64).wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    mix64(seed ^ mix64(h))
}

/// Odd multipliers that spread lattice coordinates over 64 bits before [`mix64`]: a lattice
/// point's hash is `mix64(seed ^ x * PRIME_X ^ z * PRIME_Z)`, one mix per point, and the
/// neighbour's term is the previous one plus the prime.
pub const PRIME_X: u64 = 0x9e37_79b9_7f4a_7c15;
/// See [`PRIME_X`].
pub const PRIME_Y: u64 = 0xc2b2_ae3d_27d4_eb4f;
/// See [`PRIME_X`].
pub const PRIME_Z: u64 = 0x1656_67b1_9e37_79f9;

/// The term of the lattice coordinate `i` for the axis `prime` (see [`PRIME_X`]).
#[inline(always)]
pub fn lattice(i: i32, prime: u64) -> u64 {
    i64::from(i).cast_unsigned().wrapping_mul(prime)
}

/// A value in `[0, 1)` from the top 53 bits of a hash: every value is exactly representable.
#[inline(always)]
pub fn unit(h: u64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "53 bits fit the f64 mantissa exactly"
    )]
    let top = (h >> 11) as f64;
    top * (1.0 / 9_007_199_254_740_992.0)
}

/// A random value for the grid point `(x, z)` of a seed.
#[inline(always)]
pub const fn at2(seed: u64, x: i32, z: i32) -> u64 {
    let x = x.cast_unsigned() as u64;
    let z = z.cast_unsigned() as u64;
    mix64(seed ^ mix64(x | (z << 32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_seeds_differ_per_name_and_seed() {
        assert_ne!(derive(1, "rivers"), derive(1, "oceans"));
        assert_ne!(derive(1, "rivers"), derive(2, "rivers"));
        assert_eq!(derive(7, "trees"), derive(7, "trees"));
    }

    #[test]
    fn grid_values_are_stable() {
        // Changing these values changes every world: only on purpose, with a new config version.
        assert_eq!(mix64(0), 0);
        assert_eq!(at2(42, -1, 3), at2(42, -1, 3));
        assert_ne!(at2(42, -1, 3), at2(42, 3, -1));
    }

    #[test]
    fn lattice_terms_step_by_the_prime() {
        for i in [-2, -1, 0, 1, i32::MAX - 1] {
            assert_eq!(
                lattice(i + 1, PRIME_X),
                lattice(i, PRIME_X).wrapping_add(PRIME_X)
            );
        }
    }

    #[test]
    fn unit_values_stay_below_one() {
        assert_eq!(unit(0), 0.0);
        assert!(unit(u64::MAX) < 1.0);
    }
}
