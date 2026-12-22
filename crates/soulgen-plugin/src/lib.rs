//! SoulGen as a Soulshale plugin: registers the chunk generator `soulgen`, which worlds choose
//! with `generator = "plugin:soulgen[:<preset>]"`, and adapts SoulGen's pipeline to Soulshale's
//! generation steps (`docs/ARCHITECTURE.md`, "Who does what"). SoulGen's terrain and climate
//! reach the built-in steps as density function types `soulgen:<dimension>/<input>`, which the
//! generator names in place of the inputs of the dimension's noise router.

#![forbid(unsafe_code)]

mod dimension;
mod generator;
mod resolve;

use soulshale_plugin::prelude::*;
use soulshale_plugin::slots;

/// The plugin: it only provides the generator and its density functions.
struct SoulGen;

impl Plugin for SoulGen {
    fn load(_load: &mut Load<Self>) -> Result<Self> {
        for dimension in dimension::DIMENSIONS {
            for input in dimension.inputs {
                slots::density_function(&dimension.type_name(input), move |world| {
                    generator::create_density(dimension, input, world)
                })?;
            }
        }
        // Presets and pinned world configurations live in the plugin's folder.
        let dir = soulshale_plugin::data_dir()?;
        slots::Generator::named("soulgen")
            .densities()
            .feature_rules()
            .carver_rules()
            .spawn()
            .register(move |world| generator::create(&dir, world))?;
        Ok(SoulGen)
    }
}

soulshale_plugin::export_plugin!(SoulGen);
