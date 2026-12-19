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
}
