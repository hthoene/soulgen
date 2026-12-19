//! The world spawn from a world folder's `level.dat`.

use std::fs;
use std::io::Read as _;
use std::path::Path;

use fastnbt::IntArray;
use flate2::read::GzDecoder;
use serde::Deserialize;

use crate::error::{Error, Result};

#[derive(Deserialize)]
struct LevelDat {
    #[serde(rename = "Data")]
    data: LevelData,
}

#[derive(Deserialize)]
struct LevelData {
    /// Minecraft 1.21.9 and later.
    spawn: Option<Spawn>,
    /// Before.
    #[serde(rename = "SpawnX")]
    spawn_x: Option<i32>,
    #[serde(rename = "SpawnZ")]
    spawn_z: Option<i32>,
}

#[derive(Deserialize)]
struct Spawn {
    pos: IntArray,
}

/// The spawn (x, z) of the world folder at `world`; (0, 0) when it has no `level.dat`.
pub(crate) fn read(world: &Path) -> Result<(i32, i32)> {
    let path = world.join("level.dat");
    if !path.is_file() {
        return Ok((0, 0));
    }
    let compressed = fs::read(&path).map_err(|e| Error::at(&path, e))?;
    let mut bytes = Vec::new();
    GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut bytes)
        .map_err(|e| Error::at(&path, e))?;
    let level: LevelDat = fastnbt::from_bytes(&bytes).map_err(|e| Error::at(&path, e))?;
    let data = level.data;
    if let Some(spawn) = data.spawn
        && let [x, _, z] = *spawn.pos
    {
        return Ok((x, z));
    }
    Ok((data.spawn_x.unwrap_or(0), data.spawn_z.unwrap_or(0)))
}

/// Parses `X,Z`.
pub(crate) fn parse(text: &str) -> Result<(i32, i32)> {
    let invalid = || Error::new(format!("--spawn {text}: expected X,Z"));
    let (x, z) = text.split_once(',').ok_or_else(invalid)?;
    Ok((
        x.trim().parse().map_err(|_| invalid())?,
        z.trim().parse().map_err(|_| invalid())?,
    ))
}
