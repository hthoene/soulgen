//! Organic outlines: random waves around a circle, so that round things (pools, caps, islands,
//! clearings) get lobes and dents instead of an edge drawn with compasses.

use std::f64::consts::TAU;

use crate::hash::{self, mix64};

/// The waves of an outline: three sines of whole frequencies around a circle, their phases and
/// frequencies from a seed, the higher ones weaker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lobes {
    /// Frequency, phase and amplitude of each wave.
    waves: [[f64; 3]; 3],
    /// The sum of the amplitudes.
    weight: f64,
}

impl Lobes {
    /// The lobes of `seed`, their frequencies whole numbers in `low..=high` (turns per circle).
    pub fn new(seed: u64, low: u64, high: u64) -> Self {
        let mut waves = [[0.0; 3]; 3];
        let mut weight = 0.0;
        for (k, wave) in (1..=3_u64).zip(&mut waves) {
            let h = mix64(seed ^ k.wrapping_mul(0x9e37_79b9));
            #[expect(clippy::cast_precision_loss, reason = "a small whole frequency")]
            let frequency = (low + h % (high.saturating_sub(low) + 1)) as f64;
            let phase = hash::unit(mix64(h)) * TAU;
            #[expect(clippy::cast_precision_loss, reason = "1, 2 or 3")]
            let amplitude = 1.0 / k as f64;
            *wave = [frequency, phase, amplitude];
            weight += amplitude;
        }
        Self { waves, weight }
    }

    /// The outline towards `angle` (radians): `-1..=1`.
    #[inline]
    pub fn at(&self, angle: f64) -> f64 {
        let mut sum = 0.0;
        for [frequency, phase, amplitude] in self.waves {
            sum += amplitude * (frequency * angle + phase).sin();
        }
        sum / self.weight
    }

    /// The outline towards `(dx, dz)` from the centre: `-1..=1`.
    #[inline]
    pub fn towards(&self, dx: f64, dz: f64) -> f64 {
        self.at(dz.atan2(dx))
    }
}

/// [`Lobes::new`]`(seed, low, high)` towards `angle`, for a single use.
pub fn wave(seed: u64, angle: f64, low: u64, high: u64) -> f64 {
    Lobes::new(seed, low, high).at(angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_range_closes_and_differs_by_seed() {
        let (a, b) = (Lobes::new(1, 2, 5), Lobes::new(2, 2, 5));
        let mut differs = false;
        for i in 0..360 {
            let angle = f64::from(i) / 360.0 * TAU;
            let v = a.at(angle);
            assert!((-1.0..=1.0).contains(&v));
            assert!((v - a.at(angle + TAU)).abs() < 1e-9);
            differs |= (v - b.at(angle)).abs() > 0.1;
        }
        assert!(differs);
        assert!((a.towards(0.0, 1.0) - a.at(TAU / 4.0)).abs() < 1e-12);
        assert_eq!(wave(1, 0.3, 2, 5), a.at(0.3));
    }
}
