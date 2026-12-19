//! The world model: the modules of a world composed into its 2D fields
//! ([`soulgen_core::field`]). Tools sample it without a server; the terrain reads it per chunk.
//!
//! Per column: continents give continentalness and the base height, climate the biome inputs,
//! the landforms add their blended shapes, hydrology sets the water level, carves valleys and
//! lowers the ridges input along rivers.

use soulgen_config::Config;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{
    Bounds, Climate, ColumnContext, Continents, Hydrology, Land, WaterBodies,
};
use soulgen_core::seed::WorldSeed;

use crate::hydrology::{Drainage, RiversConfig};
use crate::landforms::{Landforms, LandformsConfig};
use crate::{climate, continents};

/// The Overworld's sea level, until the host tells it (ROADMAP S6).
pub const SEA_LEVEL: i32 = 63;

/// Fields that need the landforms and hydrology; of the climate fields only the ridges do
/// (rivers lower them).
const SHAPED: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::WaterLevel,
    Field::River,
    Field::Landform,
    Field::Ridges,
]);

/// The world model of one world: immutable, shared by every thread.
#[derive(Debug)]
pub struct Model {
    sea_level: i32,
    continents: Box<dyn Continents>,
    climate: Box<dyn Climate>,
    landforms: Landforms,
    hydrology: Box<dyn Hydrology>,
}

impl Model {
    /// The model of a world with `config` and `seed`.
    pub fn new(config: &Config, seed: WorldSeed) -> soulgen_core::Result<Self> {
        let continents = config
            .section::<continents::ContinentsConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let climate = config
            .section::<climate::ClimateConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let landforms = config
            .section::<LandformsConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let rivers = config
            .section::<RiversConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let sea_level = SEA_LEVEL;
        Ok(Self {
            sea_level,
            continents: Box::new(continents::CellContinents::new(
                &continents,
                seed,
                sea_level,
            )),
            climate: Box::new(climate::ZonedClimate::new(&climate, seed)),
            landforms: Landforms::new(&landforms, seed),
            hydrology: Box::new(Drainage::new(&rivers, seed, sea_level)),
        })
    }

    fn column_at(&self, x: i32, z: i32, fields: FieldSet) -> ColumnSample {
        let at = self.context(f64::from(x), f64::from(z));
        let mut out = ColumnSample {
            climate: at.climate,
            ..ColumnSample::default()
        };
        if !fields.contains_any(SHAPED) {
            return out;
        }
        let (ground, landform) = self.landforms.ground(&at);
        out.landform = landform;
        let water = self.hydrology.sample(&at, ground, self);
        out.height = ground - water.carve;
        out.water_level = water.level;
        out.river = water.river;
        out.climate.ridges = climate::along_river(out.climate.ridges, water.river);
        out
    }
}

impl Model {
    /// What continents and climate say about the column at `(x, z)`.
    fn context(&self, x: f64, z: f64) -> ColumnContext {
        let continent = self.continents.sample(x, z);
        ColumnContext {
            x,
            z,
            continent,
            climate: self.climate.sample(x, z, &continent),
        }
    }
}

impl Land for Model {
    fn column(&self, x: f64, z: f64) -> (ColumnContext, f32) {
        let at = self.context(x, z);
        (at, self.landforms.ground(&at).0)
    }

    fn land_bounds(&self, cell: [i32; 2]) -> Option<Bounds> {
        self.continents.land_bounds(cell)
    }
}

impl WorldModel for Model {
    fn water_bodies(&self, area: Bounds, out: &mut WaterBodies) {
        self.hydrology.water_bodies(area, self, out);
    }

    fn sea_level(&self) -> i32 {
        self.sea_level
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        self.landforms.name(index)
    }

    fn sample(&self, positions: &[[i32; 2]], fields: FieldSet, out: &mut [ColumnSample]) {
        for ([x, z], o) in positions.iter().zip(out) {
            *o = self.column_at(*x, *z, fields);
        }
    }
}
