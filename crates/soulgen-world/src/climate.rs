//! Climate: temperature, humidity and the other inputs from which the built-in biome source
//! chooses every Vanilla biome.
//!
//! [`NoiseClimate`] is a placeholder until ROADMAP W2: independent fractal noise per input,
//! enough for field previews; it does not yet guarantee that every biome occurs.

use soulgen_core::field::ClimateSample;
use soulgen_core::role::{Climate, ContinentSample};
use soulgen_core::seed::WorldSeed;
use soulgen_noise::{Fractal, FractalParams};

/// Placeholder climate: one fractal per biome input.
#[derive(Debug)]
pub(crate) struct NoiseClimate {
    temperature: Fractal,
    humidity: Fractal,
    erosion: Fractal,
    ridges: Fractal,
}

impl NoiseClimate {
    pub(crate) fn new(seed: WorldSeed) -> Self {
        let seed = seed.derive("climate");
        let fractal = |part: u64, wavelength: f64| {
            let params = FractalParams {
                octaves: 4,
                frequency: 1.0 / wavelength,
                ..FractalParams::default()
            };
            Fractal::new(soulgen_noise::hash::mix64(seed ^ part), params)
        };
        Self {
            temperature: fractal(1, 2560.0),
            humidity: fractal(2, 2048.0),
            erosion: fractal(3, 1280.0),
            ridges: fractal(4, 768.0),
        }
    }
}

impl Climate for NoiseClimate {
    fn sample(&self, x: f64, z: f64, continent: &ContinentSample) -> ClimateSample {
        // Fractal sums rarely leave -0.4..0.4; stretched to use the inputs' whole range.
        let input = |f: &Fractal| crate::to_f32(f.sample2(x, z) * 2.5).clamp(-1.0, 1.0);
        ClimateSample {
            temperature: input(&self.temperature),
            humidity: input(&self.humidity),
            continentalness: continent.continentalness,
            erosion: input(&self.erosion),
            ridges: input(&self.ridges),
        }
    }
}
