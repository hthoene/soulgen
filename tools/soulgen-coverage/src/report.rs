//! The coverage report of a scanned world: per biome the inventory blocks found and missing,
//! blocks the inventory does not expect, and the ores per chunk against Vanilla's baseline.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::inventory::{BiomeInventory, Inventory, short};
use crate::scan::{BiomeCounts, Scan};

/// Blocks the report never lists as unexpected.
const IGNORED: &[&str] = &["minecraft:air", "minecraft:cave_air", "minecraft:void_air"];

/// The smallest Vanilla sample of a biome (in chunk volumes) whose missing blocks count as rare
/// in the biome; smaller samples tell too little.
pub(crate) const MIN_SAMPLE_CHUNKS: f64 = 100.0;

/// Blocks per chunk column of the Overworld (16 × 16 × 384), for per-volume numbers.
const CHUNK_VOLUME: f64 = 16.0 * 16.0 * 384.0;

/// What a Vanilla world measured (`data/vanilla/baseline.toml`): ores per chunk and every
/// block's count per biome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Baseline {
    /// What was scanned (release, generator, size).
    pub(crate) source: String,
    /// Fully generated chunks counted.
    pub(crate) chunks: u64,
    /// Per ore block.
    pub(crate) ores: BTreeMap<String, OreCount>,
    /// Per biome.
    pub(crate) biomes: BTreeMap<String, BiomeCount>,
}

/// One ore block's measured count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct OreCount {
    /// Blocks in all counted chunks.
    pub(crate) total: u64,
    /// Blocks per chunk on average.
    pub(crate) per_chunk: f64,
    /// The lowest section's lowest y it was found in.
    pub(crate) min_y: i32,
    /// The highest section's highest y it was found in.
    pub(crate) max_y: i32,
}

/// One biome's measured blocks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct BiomeCount {
    /// Its volume in chunk columns (16 × 16 × 384 blocks).
    pub(crate) chunks: f64,
    /// Per block (air left out).
    pub(crate) blocks: BTreeMap<String, u64>,
}

/// The baseline a scan measures.
pub(crate) fn baseline(scan: &Scan, source: &str) -> Baseline {
    let biomes = scan
        .biomes
        .iter()
        .map(|(biome, counts)| {
            let blocks = counts
                .blocks
                .iter()
                .filter(|(block, _)| !IGNORED.contains(&block.as_str()))
                .map(|(block, &count)| (block.clone(), count))
                .collect();
            let chunks = ratio(counts.volume, 1) / CHUNK_VOLUME;
            (biome.clone(), BiomeCount { chunks, blocks })
        })
        .collect();
    Baseline {
        source: source.to_owned(),
        chunks: scan.chunks,
        ores: ore_counts(scan),
        biomes,
    }
}

fn ore_counts(scan: &Scan) -> BTreeMap<String, OreCount> {
    scan.ores
        .iter()
        .map(|(block, rows)| {
            let total: u64 = rows.values().sum();
            let count = OreCount {
                total,
                per_chunk: ratio(total, scan.chunks),
                min_y: rows.keys().next().map_or(0, |row| row * 16),
                max_y: rows.keys().next_back().map_or(0, |row| row * 16 + 15),
            };
            (block.clone(), count)
        })
        .collect()
}

/// The totals of a report, for the exit status and the summary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Totals {
    /// Inventory biomes that do not occur in the world.
    pub(crate) missing_biomes: usize,
    /// Natural inventory blocks not found in their biome although the Vanilla baseline has
    /// them there (all missing ones without a baseline).
    pub(crate) missing_blocks: usize,
    /// Natural inventory blocks not found in their biome that the Vanilla baseline lacks too.
    pub(crate) missing_rare: usize,
    /// Blocks found in the world that no biome of the inventory has.
    pub(crate) unknown_blocks: usize,
}

impl Totals {
    /// Whether the world has every biome and every block Vanilla has in it.
    pub(crate) fn complete(self) -> bool {
        self.missing_biomes == 0 && self.missing_blocks == 0
    }
}

/// One biome's comparison.
struct BiomeCheck<'a> {
    /// Natural blocks not found that the baseline has in the biome.
    missing: Vec<&'a str>,
    /// Natural blocks not found that the baseline lacks in the biome too.
    rare: Vec<&'a str>,
    /// Blocks found that the biome's inventory lacks, with their counts.
    from_elsewhere: Vec<String>,
}

fn check<'a>(
    biome: &str,
    entry: &'a BiomeInventory,
    counts: &'a BiomeCounts,
    baseline: Option<&Baseline>,
) -> BiomeCheck<'a> {
    // Without a large enough Vanilla sample of the biome every block counts as one it has.
    let sample = baseline
        .and_then(|b| b.biomes.get(biome))
        .filter(|counts| counts.chunks >= MIN_SAMPLE_CHUNKS);
    let in_vanilla = |block: &str| sample.is_none_or(|counts| counts.blocks.contains_key(block));
    let (missing, rare) = entry
        .natural
        .keys()
        .filter(|block| !counts.blocks.contains_key(*block))
        .partition(|block| in_vanilla(block));
    let from_elsewhere = counts
        .blocks
        .iter()
        .filter(|(block, _)| {
            !entry.natural.contains_key(*block)
                && !entry.structure_only.contains_key(*block)
                && !IGNORED.contains(&block.as_str())
        })
        .map(|(block, count)| format!("{} ({count})", short(block)))
        .collect();
    let short_all = |blocks: Vec<&'a String>| blocks.into_iter().map(|b| short(b)).collect();
    BiomeCheck {
        missing: short_all(missing),
        rare: short_all(rare),
        from_elsewhere,
    }
}

/// Writes the report; returns it with its totals.
pub(crate) fn render(
    scan: &Scan,
    inventory: &Inventory,
    baseline: Option<&Baseline>,
    world: &str,
) -> (String, Totals) {
    let mut totals = Totals::default();
    let mut table = String::from(
        "## Biomes\n\n| Biome | Volume (chunks) | Natural found | Missing | Missing, rare | \
         From elsewhere |\n|---|---:|---:|---:|---:|---:|\n",
    );
    let mut details = String::new();
    for (biome, entry) in &inventory.biomes {
        let Some(counts) = scan.biomes.get(biome) else {
            totals.missing_biomes += 1;
            let _ = writeln!(table, "| {} | 0 | – | not in world | – | – |", short(biome));
            continue;
        };
        let result = check(biome, entry, counts, baseline);
        totals.missing_blocks += result.missing.len();
        totals.missing_rare += result.rare.len();
        let found = entry.natural.len() - result.missing.len() - result.rare.len();
        let _ = writeln!(
            table,
            "| {} | {:.1} | {found}/{} | {} | {} | {} |",
            short(biome),
            ratio(counts.volume, 1) / CHUNK_VOLUME,
            entry.natural.len(),
            result.missing.len(),
            result.rare.len(),
            result.from_elsewhere.len(),
        );
        if !(result.missing.is_empty()
            && result.rare.is_empty()
            && result.from_elsewhere.is_empty())
        {
            let _ = writeln!(details, "### {}\n", short(biome));
            list(&mut details, "Missing", &result.missing);
            list(&mut details, "Missing, rare", &result.rare);
            list(&mut details, "From elsewhere", &result.from_elsewhere);
            details.push('\n');
        }
    }
    for biome in scan.biomes.keys() {
        if !inventory.biomes.contains_key(biome) {
            let _ = writeln!(table, "| {biome} (not in inventory) | | | | | |");
        }
    }
    let unknown = unknown_blocks(scan, inventory);
    totals.unknown_blocks = unknown.len();

    let mut out = String::new();
    let _ = write!(
        out,
        "# Coverage report\n\nWorld: `{world}`. Inventory: Minecraft {}. Baseline: {}. \
         Chunks: {} fully generated ({} unfinished skipped, {} unreadable).\n\n",
        inventory.minecraft,
        baseline.map_or("none", |b| b.source.as_str()),
        scan.chunks,
        scan.unfinished,
        scan.errors,
    );
    for message in &scan.error_messages {
        let _ = writeln!(out, "- read error: {message}");
    }
    let _ = write!(
        out,
        "**Summary:** {} of {} biomes in the world. Natural blocks not found in their biome: \
         {} that Vanilla has there (*missing*), {} that the Vanilla sample lacks there too \
         (*missing, rare*; only for biomes sampled with at least {MIN_SAMPLE_CHUNKS} chunk \
         volumes). {} blocks of the world are in no biome of the inventory.\n\n\
         *From elsewhere*: found in a biome, neither natural nor from its structures there \
         (features and structures reaching over a biome border, or gaps of the inventory).\n\n",
        inventory.biomes.len() - totals.missing_biomes,
        inventory.biomes.len(),
        totals.missing_blocks,
        totals.missing_rare,
        totals.unknown_blocks,
    );
    if !unknown.is_empty() {
        let _ = writeln!(out, "Not in the inventory: {}\n", unknown.join(", "));
    }
    ores(&mut out, scan, baseline);
    out.push_str(&table);
    let _ = write!(out, "\n## Details\n\n{details}");
    (out, totals)
}

/// Blocks of the world that no biome of the inventory has, with their counts.
fn unknown_blocks(scan: &Scan, inventory: &Inventory) -> Vec<String> {
    let mut found: BTreeMap<&str, u64> = BTreeMap::new();
    for counts in scan.biomes.values() {
        for (block, count) in &counts.blocks {
            *found.entry(block.as_str()).or_default() += count;
        }
    }
    found
        .into_iter()
        .filter(|(block, _)| {
            !IGNORED.contains(block)
                && !inventory.biomes.values().any(|entry| {
                    entry.natural.contains_key(*block) || entry.structure_only.contains_key(*block)
                })
        })
        .map(|(block, count)| format!("{} ({count})", short(block)))
        .collect()
}

fn ores(out: &mut String, scan: &Scan, baseline: Option<&Baseline>) {
    out.push_str(
        "## Ores\n\nBlocks per chunk (16 × 16 × 384) and per million blocks, the heights they \
         were found at, and the ratio to the Vanilla baseline.\n\n\
         | Ore | Total | Per chunk | Per million | Heights | Vanilla per chunk | Ratio |\n\
         |---|---:|---:|---:|---|---:|---:|\n",
    );
    let mut counts = ore_counts(scan);
    // Ores of the baseline the world lacks show as zero.
    for block in baseline.into_iter().flat_map(|b| b.ores.keys()) {
        counts.entry(block.clone()).or_insert(OreCount {
            total: 0,
            per_chunk: 0.0,
            min_y: 0,
            max_y: 0,
        });
    }
    for (block, count) in counts {
        let vanilla = baseline.and_then(|b| b.ores.get(&block));
        let (vanilla_text, ratio) = match vanilla {
            Some(v) if v.per_chunk > 0.0 => (
                format!("{:.2}", v.per_chunk),
                format!("{:.2}", count.per_chunk / v.per_chunk),
            ),
            _ => (String::from("–"), String::from("–")),
        };
        let _ = writeln!(
            out,
            "| {} | {} | {:.2} | {:.1} | {}..{} | {vanilla_text} | {ratio} |",
            short(&block),
            count.total,
            count.per_chunk,
            count.per_chunk / CHUNK_VOLUME * 1e6,
            count.min_y,
            count.max_y,
        );
    }
    out.push('\n');
}

fn list(out: &mut String, title: &str, blocks: &[impl AsRef<str>]) {
    if !blocks.is_empty() {
        let names: Vec<&str> = blocks.iter().map(AsRef::as_ref).collect();
        let _ = writeln!(out, "- {title} ({}): {}", blocks.len(), names.join(", "));
    }
}

/// `a / b` (0 for `b == 0`).
#[expect(
    clippy::cast_precision_loss,
    reason = "block counts stay far below 2^52"
)]
fn ratio(a: u64, b: u64) -> f64 {
    if b == 0 { 0.0 } else { a as f64 / b as f64 }
}
