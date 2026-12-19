//! The fantasy dial (`docs/design/fantasy-nature.md`, section 5): one switch and one intensity
//! for every fantasy element at once (floating islands, volcanoes, crystal fields, ...). Natural
//! elements (sea stacks, cenotes, giant trees) keep their own frequencies; the calm preset
//! switches fantasy off.

use soulgen_config::{Problems, Section};

soulgen_config::options! {
    /// Fantasy: the elements beyond the realistic look, all at once.
    pub struct FantasyConfig {
        /// Whether fantasy elements appear at all. Off, the world keeps its natural highlights
        /// only (the calm preset).
        pub enabled: bool = true;
        /// How often fantasy elements appear, as a factor on each one's frequency: 0 none, 1
        /// as tuned, 2 twice as often.
        pub intensity: f64 = 1.0, 0.0..=2.0;
    }
}

impl FantasyConfig {
    /// The factor on the frequency of a fantasy element: the intensity, `0` when switched off.
    pub fn factor(&self) -> f64 {
        if self.enabled { self.intensity } else { 0.0 }
    }
}

impl Section for FantasyConfig {
    const NAME: &'static str = "fantasy";

    fn rules(&self, _: &mut Problems) {}
}
