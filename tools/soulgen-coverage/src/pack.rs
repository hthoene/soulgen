//! Reading Vanilla's data on this machine: the `data/` folder and `version.json` of the server
//! jar and the reports of Mojang's data generator, as `scripts/vanilla-data.sh` lays them out.
//! Nothing of it is committed; the tool derives its own tables from it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rustc_hash::FxHashSet;
use serde_json::Value;

use crate::error::{Error, Result};

/// The only namespace of Vanilla's data.
const NAMESPACE: &str = "minecraft";

/// Vanilla's data, read on demand.
#[derive(Debug)]
pub(crate) struct Pack {
    /// `<dir>/data/minecraft`.
    data: PathBuf,
    /// `<dir>/reports`.
    reports: PathBuf,
    /// The release, e.g. `26.4.1`.
    version: String,
    /// Every block's key.
    blocks: FxHashSet<String>,
}

impl Pack {
    /// Opens the data `scripts/vanilla-data.sh` prepared in `dir`.
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        let version = read_json(&dir.join("version.json"))?;
        let version = version["id"]
            .as_str()
            .ok_or_else(|| Error::at(&dir.join("version.json"), "no \"id\""))?
            .to_owned();
        let reports = dir.join("reports");
        let blocks_path = reports.join("blocks.json");
        let Value::Object(blocks) = read_json(&blocks_path)? else {
            return Err(Error::at(&blocks_path, "not an object"));
        };
        Ok(Self {
            data: dir.join("data").join(NAMESPACE),
            reports,
            version,
            blocks: blocks.into_iter().map(|(key, _)| key).collect(),
        })
    }

    /// The release, e.g. `26.4.1`.
    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    /// Whether `key` names a block.
    pub(crate) fn is_block(&self, key: &str) -> bool {
        self.blocks.contains(key)
    }

    /// The file of `id` (`minecraft:a/b`) in the registry folder `registry` with `extension`.
    fn file(&self, registry: &str, id: &str, extension: &str) -> Result<PathBuf> {
        let path = id
            .strip_prefix("minecraft:")
            .ok_or_else(|| Error::new(format!("{id:?} is not in the {NAMESPACE} namespace")))?;
        Ok(self.data.join(registry).join(format!("{path}.{extension}")))
    }

    /// The JSON entry `id` of the registry folder `registry` (e.g. `worldgen/feature`).
    pub(crate) fn json(&self, registry: &str, id: &str) -> Result<Value> {
        read_json(&self.file(registry, id, "json")?)
    }

    /// Whether the registry folder `registry` has the entry `id`.
    pub(crate) fn has(&self, registry: &str, id: &str) -> bool {
        self.file(registry, id, "json")
            .is_ok_and(|path| path.is_file())
    }

    /// Every entry of the registry folder `registry`, sorted.
    pub(crate) fn ids(&self, registry: &str) -> Result<Vec<String>> {
        let root = self.data.join(registry);
        let mut ids = Vec::new();
        collect_ids(&root, &root, &mut ids)?;
        ids.sort();
        Ok(ids)
    }

    /// The folder of the structure templates.
    pub(crate) fn structure_dir(&self) -> PathBuf {
        self.data.join("structure")
    }

    /// The bytes of the structure template `id` (gzip compressed NBT), `None` if Vanilla
    /// lacks it (pools name a few missing templates; the game places nothing for them).
    pub(crate) fn template(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let path = self.file("structure", id, "nbt")?;
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::at(&path, e)),
        }
    }

    /// The blocks of the block tag `tag` (with or without `#`), nested tags expanded.
    pub(crate) fn block_tag(&self, tag: &str) -> Result<BTreeSet<String>> {
        self.tag("block", tag)
    }

    /// The biomes of the biome tag `tag` (with or without `#`), nested tags expanded.
    pub(crate) fn biome_tag(&self, tag: &str) -> Result<BTreeSet<String>> {
        self.tag("worldgen/biome", tag)
    }

    fn tag(&self, kind: &str, tag: &str) -> Result<BTreeSet<String>> {
        let mut out = BTreeSet::new();
        let mut pending = vec![tag.trim_start_matches('#').to_owned()];
        let mut seen = BTreeSet::new();
        while let Some(tag) = pending.pop() {
            if !seen.insert(tag.clone()) {
                continue;
            }
            let file = self.json(&format!("tags/{kind}"), &tag)?;
            for value in file["values"].as_array().into_iter().flatten() {
                // An entry is a key or `{"id": key, "required": false}`.
                let Some(entry) = value.as_str().or_else(|| value["id"].as_str()) else {
                    continue;
                };
                match entry.strip_prefix('#') {
                    Some(nested) => pending.push(nested.to_owned()),
                    None => {
                        out.insert(entry.to_owned());
                    }
                }
            }
        }
        Ok(out)
    }

    /// The biomes the Overworld's biome source places (Mojang's biome parameter report).
    pub(crate) fn overworld_biomes(&self) -> Result<BTreeSet<String>> {
        let path = self
            .reports
            .join("biome_parameters")
            .join(NAMESPACE)
            .join("overworld.json");
        let report = read_json(&path)?;
        let biomes = report["biomes"]
            .as_array()
            .ok_or_else(|| Error::at(&path, "no \"biomes\" list"))?;
        Ok(biomes
            .iter()
            .filter_map(|entry| entry["biome"].as_str().map(str::to_owned))
            .collect())
    }

    /// The Overworld's lowest block row and height.
    pub(crate) fn overworld_height(&self) -> Result<(i32, i32)> {
        let dimension = self.json("dimension_type", "minecraft:overworld")?;
        let number = |key: &str| {
            dimension[key]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| Error::new(format!("dimension type overworld: no {key:?}")))
        };
        Ok((number("min_y")?, number("height")?))
    }
}

/// Reads and parses a JSON file.
pub(crate) fn read_json(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path).map_err(|e| Error::at(path, e))?;
    serde_json::from_str(&text).map_err(|e| Error::at(path, e))
}

/// Adds the ids (`minecraft:<relative path without .json>`) of the JSON files below `dir`.
fn collect_ids(root: &Path, dir: &Path, ids: &mut Vec<String>) -> Result<()> {
    let entries = fs::read_dir(dir).map_err(|e| Error::at(dir, e))?;
    for entry in entries {
        let path = entry.map_err(|e| Error::at(dir, e))?.path();
        if path.is_dir() {
            collect_ids(root, &path, ids)?;
        } else if path.extension().is_some_and(|e| e == "json")
            && let Ok(relative) = path.with_extension("").strip_prefix(root)
        {
            let relative = relative.to_string_lossy().replace('\\', "/");
            ids.push(format!("{NAMESPACE}:{relative}"));
        }
    }
    Ok(())
}
