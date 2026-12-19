//! Vanilla's biome table of a dimension (the multi-noise parameter list), read at run time from
//! the reports of Mojang's data generator (`scripts/vanilla-data.sh <dir>` writes
//! `<dir>/reports/biome_parameters/minecraft/<dimension>.json`; Mojang's data is never
//! committed). It chooses biomes from SoulGen's climate fields exactly like the host's biome
//! source: the entry nearest to the inputs (squared distance to its parameter intervals, in
//! Vanilla's fixed-point units) wins.
//!
//! Lookups are fast through a memo per [`Layer`] (one depth): the space of climate inputs is cut
//! into cells by every interval border of the table; per cell the best entry that contains it
//! is computed once, and only the few entries that could still beat it (entries that are closer
//! in depth, like cave biomes) are checked per lookup.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// The climate inputs of an entry, in the order of [`soulgen_core::field::ClimateSample`]:
/// temperature, humidity, continentalness, erosion, weirdness (ridges).
const CLIMATE: [&str; 5] = [
    "temperature",
    "humidity",
    "continentalness",
    "erosion",
    "weirdness",
];
/// Vanilla's fixed-point factor of biome parameters.
const QUANTUM: f32 = 10_000.0;
/// Memo value of a cell not computed yet.
const UNSET: u32 = u32::MAX;
/// Memo value of a cell that no entry contains.
const NONE: u32 = u32::MAX - 1;

type Error = Box<dyn std::error::Error>;

/// One entry: a biome over intervals of the inputs.
#[derive(Debug, Clone)]
struct Entry {
    biome: u16,
    /// Climate intervals, quantized, `min <= max`.
    climate: [(i64, i64); 5],
    depth: (i64, i64),
    offset: i64,
}

/// A dimension's biome table.
#[derive(Debug)]
pub(crate) struct BiomeTable {
    /// Biome names, in order of first appearance in the table.
    names: Vec<String>,
    entries: Vec<Entry>,
    /// Sorted distinct interval borders per climate input.
    borders: [Vec<i64>; 5],
}

impl BiomeTable {
    /// The table of `dimension` (`overworld`) from Vanilla's data in `vanilla_dir`.
    pub(crate) fn load(vanilla_dir: &Path, dimension: &str) -> Result<Self, Error> {
        let path = vanilla_dir
            .join("reports/biome_parameters/minecraft")
            .join(format!("{dimension}.json"));
        let text = std::fs::read_to_string(&path).map_err(|e| {
            format!(
                "{}: {e} (prepare it with scripts/vanilla-data.sh <dir>)",
                path.display()
            )
        })?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()).into())
    }

    fn parse(text: &str) -> Result<Self, Error> {
        let json: serde_json::Value = serde_json::from_str(text)?;
        let list = json
            .get("biomes")
            .and_then(|b| b.as_array())
            .ok_or("no biomes list")?;
        let mut table = Self {
            names: Vec::new(),
            entries: Vec::with_capacity(list.len()),
            borders: Default::default(),
        };
        for item in list {
            let name = item
                .get("biome")
                .and_then(|b| b.as_str())
                .ok_or("an entry without biome")?;
            let biome = if let Some(i) = table.names.iter().position(|n| n == name) {
                i
            } else {
                table.names.push(name.to_owned());
                table.names.len() - 1
            };
            let params = item
                .get("parameters")
                .ok_or("an entry without parameters")?;
            let mut climate = [(0, 0); 5];
            for (range, key) in climate.iter_mut().zip(CLIMATE) {
                *range = interval(params.get(key), key)?;
            }
            let entry = Entry {
                biome: u16::try_from(biome)?,
                climate,
                depth: interval(params.get("depth"), "depth")?,
                offset: interval(params.get("offset"), "offset")?.0,
            };
            table.entries.push(entry);
        }
        for (k, borders) in table.borders.iter_mut().enumerate() {
            *borders = table
                .entries
                .iter()
                .flat_map(|e| [e.climate[k].0, e.climate[k].1])
                .collect();
            borders.sort_unstable();
            borders.dedup();
        }
        if table.entries.is_empty() {
            return Err("the table is empty".into());
        }
        Ok(table)
    }

    /// Every biome the table can choose, namespaced (`minecraft:plains`).
    pub(crate) fn names(&self) -> &[String] {
        &self.names
    }

    /// Lookups at depth `depth` (0 is the surface; Overworld caves lie around 0.2–0.9).
    pub(crate) fn layer(&self, depth: f32) -> Layer<'_> {
        let depth = quantize(depth);
        let cells = self.borders.iter().map(|b| b.len().max(2) - 1).product();
        let mut contenders: Vec<(i64, u32)> = self
            .entries
            .iter()
            .zip(0_u32..)
            .map(|(e, i)| (span(depth, e.depth).pow(2) + e.offset.pow(2), i))
            .collect();
        contenders.sort_unstable();
        Layer {
            table: self,
            depth,
            contenders,
            memo: (0..cells).map(|_| AtomicU32::new(UNSET)).collect(),
        }
    }
}

/// Lookups in a [`BiomeTable`] at one depth; shareable between threads.
#[derive(Debug)]
pub(crate) struct Layer<'t> {
    table: &'t BiomeTable,
    depth: i64,
    /// Every entry with its distance from this depth alone (`depth² + offset²`), nearest first:
    /// an entry can only beat a cell's best if this is smaller.
    contenders: Vec<(i64, u32)>,
    /// Per cell: the best entry containing the cell, [`NONE`] or [`UNSET`].
    memo: Vec<AtomicU32>,
}

impl Layer<'_> {
    /// The index (into [`BiomeTable::names`]) of the biome chosen for the inputs `climate`
    /// (temperature, humidity, continentalness, erosion, ridges).
    pub(crate) fn biome(&self, climate: [f32; 5]) -> u16 {
        let point = climate.map(quantize);
        let (cell, center) = self.cell(&point);
        let mut best = (i64::MAX, u32::MAX);
        if let Some(slot) = self.memo.get(cell) {
            let mut known = slot.load(Ordering::Relaxed);
            if known == UNSET {
                known = self.best_containing(&center);
                slot.store(known, Ordering::Relaxed);
            }
            if let Some(entry) = self.table.entries.get(known as usize) {
                best = (self.distance(entry, &point), known);
            }
        }
        for &(floor, index) in &self.contenders {
            if floor >= best.0 {
                break;
            }
            if let Some(entry) = self.table.entries.get(index as usize) {
                let d = self.distance(entry, &point);
                if d < best.0 || (d == best.0 && index < best.1) {
                    best = (d, index);
                }
            }
        }
        self.table
            .entries
            .get(best.1 as usize)
            .map_or(0, |e| e.biome)
    }

    /// The memo index of the cell holding `point` and a point inside that cell.
    fn cell(&self, point: &[i64; 5]) -> (usize, [i64; 5]) {
        let (mut index, mut center) = (0, [0; 5]);
        for (k, borders) in self.table.borders.iter().enumerate() {
            let cells = borders.len().max(2) - 1;
            let i = borders
                .partition_point(|b| *b <= point[k])
                .saturating_sub(1)
                .min(cells - 1);
            let (low, high) = (
                borders[i],
                borders.get(i + 1).copied().unwrap_or(borders[i]),
            );
            center[k] = i64::midpoint(low, high);
            index = index * cells + i;
        }
        (index, center)
    }

    /// The nearest entry among those whose climate intervals contain `center` (a cell's inner
    /// point), or [`NONE`].
    fn best_containing(&self, center: &[i64; 5]) -> u32 {
        let mut best = (i64::MAX, NONE);
        for &(floor, index) in &self.contenders {
            if floor >= best.0 {
                break;
            }
            let Some(entry) = self.table.entries.get(index as usize) else {
                continue;
            };
            let inside = entry
                .climate
                .iter()
                .zip(center)
                .all(|(&(low, high), v)| low < *v && *v < high);
            // Nearest first: the first one containing it is the best.
            if inside {
                best = (floor, index);
            }
        }
        best.1
    }

    fn distance(&self, entry: &Entry, point: &[i64; 5]) -> i64 {
        let climate: i64 = entry
            .climate
            .iter()
            .zip(point)
            .map(|(&range, &v)| span(v, range).pow(2))
            .sum();
        climate + span(self.depth, entry.depth).pow(2) + entry.offset.pow(2)
    }
}

/// How far `v` lies outside `(min, max)` (0 inside).
fn span(v: i64, (min, max): (i64, i64)) -> i64 {
    (min - v).max(v - max).max(0)
}

/// Vanilla's fixed-point value of a parameter (`f32` arithmetic, truncated, as Vanilla does).
#[expect(
    clippy::cast_possible_truncation,
    reason = "biome inputs are within a few units; Vanilla truncates the same way"
)]
fn quantize(v: f32) -> i64 {
    (v * QUANTUM) as i64
}

/// A parameter of the report as Vanilla holds it (`f32`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "Vanilla's parameters are floats"
)]
fn as_float(v: f64) -> f32 {
    v as f32
}

/// A parameter: a number (a point) or `[min, max]`.
fn interval(value: Option<&serde_json::Value>, key: &str) -> Result<(i64, i64), Error> {
    let number = |v: &serde_json::Value| -> Result<i64, Error> {
        let f = v.as_f64().ok_or_else(|| format!("{key} is not a number"))?;
        Ok(quantize(as_float(f)))
    };
    match value {
        Some(serde_json::Value::Array(pair)) if pair.len() == 2 => {
            let (a, b) = (number(&pair[0])?, number(&pair[1])?);
            Ok((a.min(b), a.max(b)))
        }
        Some(v) => number(v).map(|n| (n, n)),
        None => Err(format!("an entry without {key}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small table like Vanilla's: surface entries at depth 0 and 1 cover the space, a cave
    /// entry wins underground where it is humid.
    const TABLE: &str = r#"{"biomes": [
        {"biome": "cold", "parameters": {"temperature": [-1, 0], "humidity": [-1, 1],
            "continentalness": [-1.2, 1], "erosion": [-1, 1], "weirdness": [-1, 1], "depth": 0, "offset": 0}},
        {"biome": "cold", "parameters": {"temperature": [-1, 0], "humidity": [-1, 1],
            "continentalness": [-1.2, 1], "erosion": [-1, 1], "weirdness": [-1, 1], "depth": 1, "offset": 0}},
        {"biome": "warm", "parameters": {"temperature": [0, 1], "humidity": [-1, 1],
            "continentalness": [-1.2, 1], "erosion": [-1, 1], "weirdness": [-1, 1], "depth": 0, "offset": 0}},
        {"biome": "warm", "parameters": {"temperature": [0, 1], "humidity": [-1, 1],
            "continentalness": [-1.2, 1], "erosion": [-1, 1], "weirdness": [-1, 1], "depth": 1, "offset": 0}},
        {"biome": "lush", "parameters": {"temperature": [-1, 1], "humidity": [0.7, 1],
            "continentalness": [-1, 1], "erosion": [-1, 1], "weirdness": [-1, 1], "depth": [0.2, 0.9], "offset": 0}}
    ]}"#;

    #[test]
    fn the_nearest_entry_wins_at_each_depth() {
        let table = BiomeTable::parse(TABLE).unwrap();
        assert_eq!(table.names(), ["cold", "warm", "lush"]);
        let surface = table.layer(0.0);
        let caves = table.layer(0.5);
        let name = |layer: &Layer<'_>, t: f32, h: f32| {
            table.names()[usize::from(layer.biome([t, h, 0.0, 0.0, 0.0]))].clone()
        };
        assert_eq!(name(&surface, -0.5, 0.9), "cold");
        assert_eq!(name(&surface, 0.5, 0.9), "warm");
        assert_eq!(name(&caves, 0.5, 0.9), "lush");
        // Surface entries are 0.5 away in depth: lush wins while humidity is within 0.5.
        assert_eq!(name(&caves, 0.5, 0.3), "lush");
        assert_eq!(name(&caves, 0.5, 0.1), "warm");
        // Repeated lookups use the memo and agree.
        assert_eq!(name(&surface, 0.5, 0.9), "warm");
        // Outside the table's range the nearest entry still wins.
        assert_eq!(name(&surface, 1.5, 2.0), "warm");
    }
}
