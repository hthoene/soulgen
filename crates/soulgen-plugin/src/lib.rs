//! SoulGen as a Soulshale plugin: registers the chunk generator `soulgen`, which worlds choose
//! with `generator = "plugin:soulgen[:<preset>]"`, and adapts SoulGen's pipeline to Soulshale's
//! generation steps (`docs/ARCHITECTURE.md`, "Who does what").

#![forbid(unsafe_code)]

mod generator;
mod resolve;

use soulshale_plugin::prelude::*;
use soulshale_plugin::slots;

/// The plugin: it only provides the generator.
struct SoulGen;

impl Plugin for SoulGen {
    fn load(_load: &mut Load<Self>) -> Result<Self> {
        slots::generator("soulgen", false, generator::create)?;
        Ok(SoulGen)
    }
}

soulshale_plugin::export_plugin!(SoulGen);
