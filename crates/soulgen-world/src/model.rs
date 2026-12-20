//! The world model: the modules of a world composed into its 2D fields
//! ([`soulgen_core::field`]). Tools sample it without a server; the terrain reads it per chunk.
//!
//! Per column: continents give continentalness and the base height, climate the biome inputs,
//! the landforms add their blended shapes, structure sites level the ground where Vanilla's
//! surface structures may start, hydrology sets the water level, carves valleys and
//! lowers the ridges input along rivers. Last, the shaped wonders raise volcano cones and cut
//! craters, cenotes and karst bays into that ground ([`ShapedWonders`]), sited from the ground
//! before them ([`Field::Ground`]). Its sculpts add 3D shapes to the terrain density
//! ([`crate::terrain`]), not to the fields.

use std::sync::Arc;

use soulgen_config::Config;
use soulgen_core::field::{ColumnSample, Field, FieldSet, WorldModel};
use soulgen_core::role::{
    Bounds, Climate, ColumnContext, Continents, Hydrology, Land, WaterBodies,
};
use soulgen_core::sculpt::Sculpts;
use soulgen_core::seed::WorldSeed;

use crate::caves::CavesConfig;
use crate::caves::character::CaveCharacter;
use crate::depth::CaveDepth;
use crate::fantasy::FantasyConfig;
use crate::hydrology::{Drainage, LakesConfig, RiversConfig};
use crate::landforms::{Landforms, LandformsConfig};
use crate::sites::{Near, Sites, SitesConfig};
use crate::terrain::LatticeTiles;
use crate::wonders::{Nearby, ShapedWonders, WondersConfig};
use crate::{climate, continents};

/// The Overworld's sea level, until the host tells it (ROADMAP S6).
pub const SEA_LEVEL: i32 = 63;

/// The Overworld's lowest block, until the host tells it (ROADMAP S6).
pub const MIN_Y: i32 = -64;

/// Fields that need the landforms and hydrology; of the climate fields only the ridges do
/// (rivers lower them).
const SHAPED: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::Ground,
    Field::WaterLevel,
    Field::River,
    Field::Landform,
    Field::Ridges,
]);

/// Fields that need the hydrology: all shaped ones but the landform.
const WATERED: FieldSet = FieldSet::of(&[
    Field::Height,
    Field::Ground,
    Field::WaterLevel,
    Field::River,
    Field::Ridges,
]);

/// Only the structure sites: neither climate nor landforms needed.
const SITE_ONLY: FieldSet = FieldSet::of(&[Field::Site]);

/// Blocks a site's ground counts higher for the drainage, which then routes rivers around
/// structure sites (a river whose valley a site blocks still breaks through).
const SITE_OBSTACLE_BLOCKS: f32 = 24.0;

/// The world model of one world: immutable, shared by every thread.
#[derive(Debug)]
pub struct Model {
    sea_level: i32,
    continents: Box<dyn Continents>,
    climate: Box<dyn Climate>,
    glades: Option<climate::Glades>,
    landforms: Landforms,
    sites: Sites,
    hydrology: Box<dyn Hydrology>,
    sculpts: Sculpts,
    cave_depth: CaveDepth,
    cave_character: Option<CaveCharacter>,
    shaped: Option<Arc<ShapedWonders>>,
    lattice: LatticeTiles,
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
        let lakes = config
            .section::<LakesConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let sites = config
            .section::<SitesConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let wonders = config
            .section::<WondersConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let fantasy = config
            .section::<FantasyConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let caves = config
            .section::<CavesConfig>()
            .map_err(|e| soulgen_core::Error::Config(e.to_string()))?;
        let sea_level = SEA_LEVEL;
        Ok(Self {
            shaped: ShapedWonders::new(&wonders, &fantasy, seed, landforms.max_height)
                .map(Arc::new),
            sea_level,
            continents: Box::new(continents::CellContinents::new(
                &continents,
                seed,
                sea_level,
            )),
            climate: Box::new(climate::ZonedClimate::new(&climate, seed)),
            glades: climate::Glades::new(&climate, seed),
            landforms: Landforms::new(&landforms, seed),
            sites: Sites::new(&sites, seed, sea_level),
            hydrology: Box::new(Drainage::new(&rivers, &lakes, seed, sea_level)),
            sculpts: Sculpts::default(),
            cave_depth: CaveDepth::new(seed, sea_level),
            cave_character: CaveCharacter::new(&caves, seed, MIN_Y),
            lattice: LatticeTiles::new(),
        })
    }

    /// The model with `sculpts` in place of its sculpts.
    #[must_use]
    pub fn with_sculpts(mut self, sculpts: Sculpts) -> Self {
        self.sculpts = sculpts;
        self.lattice = LatticeTiles::new();
        self
    }

    /// The lattice points of the terrain, shared by all threads.
    pub(crate) fn lattice(&self) -> &LatticeTiles {
        &self.lattice
    }

    /// The sculpts: 3D shapes the terrain adds to its density.
    pub fn sculpts(&self) -> &Sculpts {
        &self.sculpts
    }

    /// The level from which the biome table's depth input counts down to the cave biomes at
    /// `(x, z)`, whose ground lies at `height` ([`crate::depth`]).
    pub fn cave_level(&self, x: f64, z: f64, height: f32) -> f32 {
        self.cave_depth.level(x, z, height)
    }

    /// The character of its caves: their provinces ([`crate::caves::character`]).
    pub fn cave_character(&self) -> Option<&CaveCharacter> {
        self.cave_character.as_ref()
    }

    /// Whether the cave biomes follow the provinces.
    pub fn has_cave_biomes(&self) -> bool {
        self.cave_character
            .as_ref()
            .is_some_and(CaveCharacter::has_biomes)
    }

    /// The wonders it shapes into its ground: they are sited from it ([`Field::Ground`]).
    pub fn shaped(&self) -> Option<&Arc<ShapedWonders>> {
        self.shaped.as_ref()
    }

    fn column_at(
        &self,
        x: i32,
        z: i32,
        fields: FieldSet,
        near: &Near,
        wonders: &Nearby,
    ) -> ColumnSample {
        let site = if fields.contains(Field::Site) {
            self.sites.weight(x, z, near)
        } else {
            0.0
        };
        if fields == SITE_ONLY {
            return ColumnSample {
                site,
                ..ColumnSample::default()
            };
        }
        let at = self.context(f64::from(x), f64::from(z));
        let mut out = ColumnSample {
            climate: at.climate,
            site,
            ..ColumnSample::default()
        };
        if let Some(glades) = &self.glades
            && let Some(humidity) = glades.humidity(at.x, at.z, |x, z| self.context(x, z))
        {
            out.climate.humidity = humidity;
        }
        if !fields.contains_any(SHAPED) {
            return out;
        }
        let (ground, landform) = self.landforms.ground(&at);
        out.landform = landform;
        if !fields.contains_any(WATERED) {
            return out;
        }
        let ground = self.sites.shape(x, z, ground, near);
        let water = self.hydrology.sample(&at, ground, self);
        out.height = self.sites.dry(x, z, ground - water.carve, &water, near);
        out.ground = out.height;
        out.water_level = water.level;
        out.river = water.river;
        if fields.contains(Field::Height) && !wonders.is_empty() {
            let site = self.sites.weight(x, z, near);
            wonders.shape(x, z, &mut out, crate::as_f32(self.sea_level), site);
        }
        out.climate.ridges =
            climate::outer_slices(climate::along_river(out.climate.ridges, water.river));
        out
    }
}

impl Model {
    /// What continents and climate say about the column at `(x, z)`. Glades are not part of
    /// it: they set only the biome input, so the drainage's rain stays as the climate makes it.
    fn context(&self, x: f64, z: f64) -> ColumnContext {
        let continent = self.continents.sample(x, z);
        ColumnContext {
            x,
            z,
            continent,
            climate: self.climate.sample(x, z, &continent),
        }
    }

    /// The sites that reach chunk (`cx`, `cz`).
    fn near(&self, cx: i32, cz: i32) -> Near {
        self.sites.near(cx, cz, &|x, z| {
            let at = self.context(x, z);
            (self.landforms.ground(&at).0, at.climate.continentalness)
        })
    }
}

impl Land for Model {
    fn column(&self, x: f64, z: f64) -> (ColumnContext, f32) {
        let at = self.context(x, z);
        let ground = self.landforms.ground(&at).0;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "lattice positions are block coordinates of the world"
        )]
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        let near = self.near(bx >> 4, bz >> 4);
        let shaped = self.sites.shape(bx, bz, ground, &near);
        let obstacle = self.sites.weight(bx, bz, &near) * SITE_OBSTACLE_BLOCKS;
        (at, shaped + obstacle)
    }

    fn cell(&self, x: f64, z: f64) -> [i32; 2] {
        self.continents.sample(x, z).cell
    }

    fn land_bounds(&self, cell: [i32; 2]) -> Option<Bounds> {
        self.continents.land_bounds(cell)
    }

    fn site(&self, x: f64, z: f64) -> f32 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "block coordinates of the world"
        )]
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        self.sites.weight(bx, bz, &self.near(bx >> 4, bz >> 4))
    }
}

impl WorldModel for Model {
    fn water_bodies(&self, area: Bounds, out: &mut WaterBodies) {
        self.hydrology.water_bodies(area, self, out);
        if let Some(shaped) = &self.shaped {
            // The lakes of craters and cenotes.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "block coordinates of an area"
            )]
            let blocks = [
                area.x0.floor() as i32,
                area.z0.floor() as i32,
                area.x1.ceil() as i32,
                area.z1.ceil() as i32,
            ];
            shaped.each(self, blocks, |s| {
                if let Some(lake) = s.lake().filter(|l| l.bounds.overlaps(&area)) {
                    out.lakes.push(lake);
                }
            });
        }
    }

    fn sea_level(&self) -> i32 {
        self.sea_level
    }

    fn landform_name(&self, index: u16) -> Option<&str> {
        self.landforms.name(index)
    }

    fn sample(&self, positions: &[[i32; 2]], fields: FieldSet, out: &mut [ColumnSample]) {
        let shaped = fields.contains_any(SHAPED.with(Field::Site));
        // Only a sample with the height has the wonders: one without is what they are sited
        // from.
        let wonders = self
            .shaped
            .as_deref()
            .filter(|_| fields.contains(Field::Height));
        let (mut near, mut nearby, mut near_chunk) = (Near::default(), Nearby::EMPTY, None);
        for ([x, z], o) in positions.iter().zip(out) {
            let chunk = (x >> 4, z >> 4);
            if shaped && near_chunk != Some(chunk) {
                near = self.near(chunk.0, chunk.1);
                nearby = wonders.map_or(Nearby::EMPTY, |w| w.chunk(self, chunk));
                near_chunk = Some(chunk);
            }
            *o = self.column_at(*x, *z, fields, &near, &nearby);
        }
    }
}
