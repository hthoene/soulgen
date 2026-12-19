//! Which blocks a feature, state provider, processor list or structure template places.
//!
//! Vanilla's feature configurations name blocks in two roles: blocks they place (a state, a
//! state provider, an ore target's state) and blocks they test (predicates, "can place on"
//! lists, replaceable tags). The walk below follows every key except the testing ones and
//! collects every block key it meets; a few feature types place blocks their configuration
//! does not name, listed in [`implicit_blocks`].

use std::collections::BTreeSet;
use std::io::Read;
use std::rc::Rc;

use flate2::read::GzDecoder;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::pack::Pack;

/// A set of block keys.
pub(crate) type Blocks = BTreeSet<String>;

/// Keys whose values test blocks instead of placing them.
const TESTING_KEYS: &[&str] = &[
    "acceptable_barrier",
    "accepted_neighbors",
    "allowed_placement",
    "allowed_search_condition",
    "allowed_tree_position",
    "block_entity_modifier",
    "can_be_placed_on",
    "can_grow_through",
    "can_place_feature",
    "can_place_on",
    "can_replace",
    "can_replace_with_air_or_fluid",
    "can_replace_with_barrier",
    "cannot_place_on",
    "cannot_replace",
    "carvable_blocks",
    "continue_through",
    "if_true",
    "input_predicate",
    "invalid_blocks",
    "location_predicate",
    "loot_table",
    "muddy_roots_in",
    "noise",
    "placement",
    "position_predicate",
    "predicate",
    "predicates",
    "processor_type",
    "project_through",
    "replaceable",
    "replaceable_blocks",
    "root_replaceable",
    "rottable_blocks",
    "target",
    "target_condition",
    "type",
    "valid_base_block",
    "valid_blocks",
];

/// Block predicate types: a whole object of one of them only tests.
const PREDICATE_TYPES: &[&str] = &[
    "minecraft:all_of",
    "minecraft:any_of",
    "minecraft:has_sturdy_face",
    "minecraft:inside_world_bounds",
    "minecraft:matching_block_tag",
    "minecraft:matching_blocks",
    "minecraft:matching_fluids",
    "minecraft:not",
    "minecraft:replaceable",
    "minecraft:solid",
    "minecraft:true",
    "minecraft:unobstructed",
    "minecraft:would_survive",
];

/// Structure processors that only keep or drop blocks.
const TESTING_PROCESSORS: &[&str] = &["minecraft:block_ignore", "minecraft:protected_blocks"];

/// Blocks that are no content: they never count as placed.
pub(crate) const NOT_CONTENT: &[&str] = &[
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:jigsaw",
    "minecraft:structure_block",
    "minecraft:structure_void",
    "minecraft:void_air",
];

/// The blocks the block age processor turns stone bricks and obsidian into.
const BLOCK_AGE: &[&str] = &[
    "minecraft:cracked_stone_bricks",
    "minecraft:crying_obsidian",
    "minecraft:mossy_stone_brick_slab",
    "minecraft:mossy_stone_brick_stairs",
    "minecraft:mossy_stone_brick_wall",
    "minecraft:mossy_stone_bricks",
];

/// The blocks a feature, tree decorator or processor of type `kind` places although its
/// configuration does not name them (Vanilla's code fixes them).
fn implicit_blocks(kind: &str, config: &Map<String, Value>) -> &'static [&'static str] {
    match kind {
        // Features.
        "minecraft:blue_ice" => &["minecraft:blue_ice"],
        "minecraft:monster_room" => &[
            "minecraft:chest",
            "minecraft:cobblestone",
            "minecraft:mossy_cobblestone",
            "minecraft:spawner",
        ],
        "minecraft:bamboo" if config.get("probability").and_then(Value::as_f64) > Some(0.0) => {
            &["minecraft:bamboo", "minecraft:podzol"]
        }
        "minecraft:bamboo" => &["minecraft:bamboo"],
        "minecraft:vines" | "minecraft:leave_vine" | "minecraft:trunk_vine" => &["minecraft:vine"],
        "minecraft:underwater_magma" => &["minecraft:magma_block"],
        "minecraft:iceberg" => &["minecraft:snow_block"],
        // Charges spreading sculk also grow sensors and shriekers.
        "minecraft:sculk_patch" => &[
            "minecraft:sculk",
            "minecraft:sculk_sensor",
            "minecraft:sculk_shrieker",
            "minecraft:sculk_vein",
        ],
        // Tree decorators.
        "minecraft:beehive" => &["minecraft:bee_nest"],
        "minecraft:cocoa" => &["minecraft:cocoa"],
        "minecraft:creaking_heart" => &["minecraft:creaking_heart"],
        "minecraft:pale_moss" => &["minecraft:pale_hanging_moss", "minecraft:pale_moss_carpet"],
        "minecraft:shelf_mushroom" => &["minecraft:shelf_mushroom"],
        // Structure processors.
        "minecraft:block_age" => BLOCK_AGE,
        _ => &[],
    }
}

/// What a structure template holds.
#[derive(Debug, Default)]
pub(crate) struct Template {
    /// The blocks it places (jigsaw blocks as their final state).
    pub(crate) blocks: Blocks,
    /// The template pools its jigsaw blocks continue with.
    pub(crate) pools: BTreeSet<String>,
}

/// The walk over Vanilla's data, with every feature, processor list and template it read.
#[derive(Debug)]
pub(crate) struct Walker<'p> {
    pack: &'p Pack,
    placed: FxHashMap<String, Rc<Blocks>>,
    configured: FxHashMap<String, Rc<Blocks>>,
    processors: FxHashMap<String, Rc<Blocks>>,
    providers: FxHashMap<String, Rc<Blocks>>,
    templates: FxHashMap<String, Rc<Template>>,
}

impl<'p> Walker<'p> {
    /// A walk over `pack`.
    pub(crate) fn new(pack: &'p Pack) -> Self {
        Self {
            pack,
            placed: FxHashMap::default(),
            configured: FxHashMap::default(),
            processors: FxHashMap::default(),
            providers: FxHashMap::default(),
            templates: FxHashMap::default(),
        }
    }

    /// The pack the walk reads.
    pub(crate) fn pack(&self) -> &'p Pack {
        self.pack
    }

    /// The blocks of the placed feature `id`.
    pub(crate) fn placed_feature(&mut self, id: &str) -> Result<Rc<Blocks>> {
        if let Some(blocks) = self.placed.get(id) {
            return Ok(Rc::clone(blocks));
        }
        // A cycle would read the entry again: mark it empty while it is walked.
        self.placed.insert(id.to_owned(), Rc::default());
        let blocks = Rc::new(self.walk_entry("worldgen/placed_feature", id)?);
        self.placed.insert(id.to_owned(), Rc::clone(&blocks));
        Ok(blocks)
    }

    /// The blocks of the configured feature `id`.
    pub(crate) fn configured_feature(&mut self, id: &str) -> Result<Rc<Blocks>> {
        if let Some(blocks) = self.configured.get(id) {
            return Ok(Rc::clone(blocks));
        }
        self.configured.insert(id.to_owned(), Rc::default());
        let blocks = Rc::new(self.walk_entry("worldgen/feature", id)?);
        self.configured.insert(id.to_owned(), Rc::clone(&blocks));
        Ok(blocks)
    }

    /// The blocks the processor list `id` turns blocks into.
    pub(crate) fn processor_list(&mut self, id: &str) -> Result<Rc<Blocks>> {
        if let Some(blocks) = self.processors.get(id) {
            return Ok(Rc::clone(blocks));
        }
        let blocks = Rc::new(self.walk_entry("worldgen/processor_list", id)?);
        self.processors.insert(id.to_owned(), Rc::clone(&blocks));
        Ok(blocks)
    }

    /// The blocks of the block state provider `id` of the registry.
    fn state_provider(&mut self, id: &str) -> Result<Rc<Blocks>> {
        if let Some(blocks) = self.providers.get(id) {
            return Ok(Rc::clone(blocks));
        }
        // A provider may name a block of its own name: mark it empty while it is walked.
        self.providers.insert(id.to_owned(), Rc::default());
        let blocks = Rc::new(self.walk_entry("worldgen/block_state_provider", id)?);
        self.providers.insert(id.to_owned(), Rc::clone(&blocks));
        Ok(blocks)
    }

    /// The structure template `id`.
    pub(crate) fn template(&mut self, id: &str) -> Result<Rc<Template>> {
        if let Some(template) = self.templates.get(id) {
            return Ok(Rc::clone(template));
        }
        let template = Rc::new(read_template(self.pack, id)?);
        self.templates.insert(id.to_owned(), Rc::clone(&template));
        Ok(template)
    }

    fn walk_entry(&mut self, registry: &str, id: &str) -> Result<Blocks> {
        let value = self.pack.json(registry, id)?;
        let mut blocks = Blocks::new();
        self.walk(&value, None, &Map::new(), &mut blocks)?;
        Ok(blocks)
    }

    /// Adds the blocks `value` places; `key` and `parent` are where it stands.
    pub(crate) fn walk(
        &mut self,
        value: &Value,
        key: Option<&str>,
        parent: &Map<String, Value>,
        out: &mut Blocks,
    ) -> Result<()> {
        match value {
            Value::Object(object) => self.walk_object(object, out),
            Value::Array(items) => {
                for item in items {
                    self.walk(item, key, parent, out)?;
                }
                Ok(())
            }
            Value::String(text) => self.walk_string(text, key, parent, out),
            _ => Ok(()),
        }
    }

    fn walk_object(&mut self, object: &Map<String, Value>, out: &mut Blocks) -> Result<()> {
        if object.contains_key("predicate_type") {
            return Ok(());
        }
        let kind =
            (object.get("type").or_else(|| object.get("processor_type"))).and_then(Value::as_str);
        if let Some(kind) = kind {
            if PREDICATE_TYPES.contains(&kind) || TESTING_PROCESSORS.contains(&kind) {
                return Ok(());
            }
            out.extend(
                implicit_blocks(kind, object)
                    .iter()
                    .map(|&block| block.to_owned()),
            );
        }
        for (key, value) in object {
            if !TESTING_KEYS.contains(&key.as_str()) {
                self.walk(value, Some(key), object, out)?;
            }
        }
        Ok(())
    }

    fn walk_string(
        &mut self,
        text: &str,
        key: Option<&str>,
        parent: &Map<String, Value>,
        out: &mut Blocks,
    ) -> Result<()> {
        let found = match key.unwrap_or_default() {
            // An inline placed feature (`{"feature": id, "placement": [...]}`) names a configured
            // feature; a feature's configuration names placed features.
            "feature" if parent.contains_key("placement") => self.configured_feature(text)?,
            "feature" | "features" | "default" => self.placed_feature(text)?,
            "fossil_structures" | "overlay_structures" => {
                Rc::new(self.template(text)?.blocks.clone())
            }
            "processors" | "fossil_processors" | "overlay_processors" => {
                self.processor_list(text)?
            }
            // A template feature's `templates` entries: `{"data": {"id": template}}`.
            "id" if !self.pack.is_block(text) && text.contains('/') => {
                Rc::new(self.template(text)?.blocks.clone())
            }
            // A state provider of the registry (`minecraft:cave_vines_body`).
            _ if self.pack.has("worldgen/block_state_provider", text) => {
                if self.pack.is_block(text) {
                    out.insert(text.to_owned());
                }
                self.state_provider(text)?
            }
            _ => {
                if let Some(tag) = text.strip_prefix('#') {
                    out.extend(self.pack.block_tag(tag)?);
                } else if self.pack.is_block(text) && !NOT_CONTENT.contains(&text) {
                    out.insert(text.to_owned());
                }
                return Ok(());
            }
        };
        out.extend(found.iter().cloned());
        Ok(())
    }
}

/// The parts of a structure template file the inventory reads.
#[derive(Deserialize)]
struct TemplateFile {
    #[serde(default)]
    palette: Vec<PaletteEntry>,
    #[serde(default)]
    palettes: Vec<Vec<PaletteEntry>>,
    #[serde(default)]
    blocks: Vec<TemplateBlock>,
}

/// A palette entry: a bare key (default properties) or a state compound (`id`, before 26.1
/// `Name`; `""` in lists that mix both).
#[derive(Deserialize)]
#[serde(untagged)]
enum PaletteEntry {
    Bare(String),
    State {
        #[serde(alias = "Name", alias = "")]
        id: String,
    },
}

impl PaletteEntry {
    fn name(&self) -> &str {
        match self {
            Self::Bare(name) | Self::State { id: name } => name,
        }
    }
}

#[derive(Deserialize)]
struct TemplateBlock {
    nbt: Option<JigsawData>,
}

/// A jigsaw block's data: the pool it continues with and the block it becomes.
#[derive(Deserialize)]
struct JigsawData {
    pool: Option<String>,
    final_state: Option<String>,
}

fn read_template(pack: &Pack, id: &str) -> Result<Template> {
    let Some(compressed) = pack.template(id)? else {
        return Ok(Template::default());
    };
    let mut bytes = Vec::new();
    GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut bytes)
        .map_err(|e| Error::new(format!("template {id}: {e}")))?;
    let file: TemplateFile =
        fastnbt::from_bytes(&bytes).map_err(|e| Error::new(format!("template {id}: {e}")))?;
    let mut template = Template::default();
    let palettes = std::iter::once(&file.palette).chain(&file.palettes);
    for entry in palettes.flatten() {
        let name = entry.name();
        if pack.is_block(name) && !NOT_CONTENT.contains(&name) {
            template.blocks.insert(name.to_owned());
        }
    }
    for jigsaw in file.blocks.into_iter().filter_map(|block| block.nbt) {
        if let Some(pool) = jigsaw.pool.filter(|pool| pool != "minecraft:empty") {
            template.pools.insert(pool);
        }
        // A state string: `minecraft:name[property=value,...]`.
        if let Some(state) = jigsaw.final_state {
            let name = state.split('[').next().unwrap_or_default();
            if pack.is_block(name) && !NOT_CONTENT.contains(&name) {
                template.blocks.insert(name.to_owned());
            }
        }
    }
    Ok(template)
}
