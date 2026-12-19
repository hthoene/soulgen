//! The world model: the modules of a world composed into its 2D fields
//! ([`soulgen_core::field`]). Tools sample it without a server; the terrain reads it per chunk.
//!
//! Per column: continents give continentalness and the base height, climate the biome inputs,
//! the landforms add their blended shapes, hydrology sets the water level and carves valleys.

use soulgen_config::Config;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{Climate, ColumnContext, Continents, Hydrology, Landform};
use soulgen_core::seed::WorldSeed;

use crate::{climate, continents, hydrology, landform};

/// The Overworld's sea level, until the host tells it (ROADMAP S6).
pub const SEA_LEVEL: i32 = 63;

/// Fields that need the landforms and hydrology; the climate fields need neither.
const SHAPED: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::WaterLevel,
    Field::River,
    Field::Landform,
]);

/// The world model of one world: immutable, shared by every thread.
#[derive(Debug)]
pub struct Model {
    sea_level: i32,
    continents: Box<dyn Continents>,
    climate: Box<dyn Climate>,
    landforms: Vec<Box<dyn Landform>>,
    hydrology: Box<dyn Hydrology>,
}

impl Model {
    /// The model of a world with `config` and `seed`.
    pub fn new(config: &Config, seed: WorldSeed) -> soulgen_core::Result<Self> {
        let continents = config
            .section::<continents::ContinentsConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let sea_level = SEA_LEVEL;
        Ok(Self {
            sea_level,
            continents: Box::new(continents::CellContinents::new(
                &continents,
                seed,
                sea_level,
            )),
            climate: Box::new(climate::NoiseClimate::new(seed)),
            landforms: vec![
                Box::new(landform::Plains::new(seed)),
                Box::new(landform::Mountains::new(seed)),
            ],
            hydrology: Box::new(hydrology::SeaOnly::new(sea_level)),
        })
    }

    fn column_at(&self, x: i32, z: i32, fields: FieldSet) -> ColumnSample {
        let (x, z) = (f64::from(x), f64::from(z));
        let continent = self.continents.sample(x, z);
        let climate = self.climate.sample(x, z, &continent);
        let mut out = ColumnSample {
            climate,
            ..ColumnSample::default()
        };
        if !fields.contains_any(SHAPED) {
            return out;
        }
        let at = ColumnContext {
            x,
            z,
            continent,
            climate,
        };
        let (mut total, mut shape, mut strongest) = (0.0, 0.0, 0.0);
        for (index, landform) in self.landforms.iter().enumerate() {
            let weight = landform.weight(&at).max(0.0);
            if weight > 0.0 {
                total += weight;
                shape += weight * landform.height(&at);
            }
            if weight > strongest {
                strongest = weight;
                out.landform = u16::try_from(index).unwrap_or(u16::MAX);
            }
        }
        let ground = continent.base_height + if total > 0.0 { shape / total } else { 0.0 };
        let water = self.hydrology.sample(&at, ground);
        out.height = ground - water.carve.max(0.0);
        out.water_level = water.level;
        out.river = water.river;
        out
    }
}

impl WorldModel for Model {
    fn sea_level(&self) -> i32 {
        self.sea_level
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        self.landforms.get(usize::from(index)).map(|l| l.name())
    }

    fn sample(&self, positions: &[[i32; 2]], fields: FieldSet, out: &mut [ColumnSample]) {
        for ([x, z], o) in positions.iter().zip(out) {
            *o = self.column_at(*x, *z, fields);
        }
    }
}
