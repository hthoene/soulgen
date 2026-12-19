//! The coverage report of a scanned world: per biome the inventory blocks found and missing,
//! blocks the inventory does not expect, each biome's share and nearest distance to spawn, and
//! the ores per chunk against Vanilla's baseline with the ore rules.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::inventory::{BiomeInventory, Inventory, short};
use crate::scan::{BiomeCounts, Scan};

/// Blocks the report never lists as unexpected.
const IGNORED: &[&str] = &["minecraft:air", "minecraft:cave_air", "minecraft:void_air"];

/// Blocks per chunk column of the Overworld (16 × 16 × 384), for per-volume numbers.
const CHUNK_VOLUME: f64 = 16.0 * 16.0 * 384.0;

/// The diamond ore blocks, counted together for the diamond rule.
const DIAMONDS: &[&str] = &["minecraft:diamond_ore", "minecraft:deepslate_diamond_ore"];

/// The fewest blocks of an ore, or of a natural block in a biome, the Vanilla rate predicts for
/// the world before its absence counts as missing; below, the world is too small to tell
/// (Vanilla itself lacks a block it should have 10 of in under 1 of 20000 such samples).
const MIN_EXPECTED: f64 = 10.0;

/// The lowest ratio of the world's leaves to what Vanilla's rates in its biomes predict: far
/// below any forest, far above a world whose trees are not written (none at all).
const MIN_LEAVES: f64 = 0.1;

/// The rules for a world's ores against the Vanilla baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OreRules {
    /// The highest ratio of diamond ore per chunk to Vanilla's.
    pub(crate) diamond_max: f64,
}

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
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Totals {
    /// Inventory biomes that do not occur in the world.
    pub(crate) missing_biomes: usize,
    /// Natural inventory blocks not found in their biome although the Vanilla baseline has
    /// them there (all missing ones without a baseline).
    pub(crate) missing_blocks: usize,
    /// Natural inventory blocks not found in their biome that the Vanilla baseline has there,
    /// but too rarely to expect one in the world's volume of the biome.
    pub(crate) unsampled: usize,
    /// Natural inventory blocks not found in their biome that the Vanilla baseline lacks too.
    pub(crate) missing_rare: usize,
    /// Blocks found in the world that no biome of the inventory has.
    pub(crate) unknown_blocks: usize,
    /// Ores of the baseline the world lacks although Vanilla's rate predicts some.
    pub(crate) missing_ores: usize,
    /// Diamond ore per chunk against Vanilla's (`None` without a baseline).
    pub(crate) diamond_ratio: Option<f64>,
    /// Whether the diamond ratio is above the rule's maximum.
    pub(crate) too_many_diamonds: bool,
    /// Whether the world has fewer than [`MIN_LEAVES`] of the leaves Vanilla's rates predict.
    pub(crate) too_few_leaves: bool,
}

impl Totals {
    /// Whether the world has every biome, every block Vanilla has in it and every ore, keeps
    /// the diamond rule and has trees.
    pub(crate) fn complete(self) -> bool {
        self.missing_biomes == 0
            && self.missing_blocks == 0
            && self.missing_ores == 0
            && !self.too_many_diamonds
            && !self.too_few_leaves
    }
}

/// One biome's comparison.
struct BiomeCheck<'a> {
    /// Natural blocks not found that the baseline has in the biome, often enough to expect
    /// [`MIN_EXPECTED`] in the world's volume of it, with the number expected.
    missing: Vec<String>,
    /// Natural blocks not found that the baseline has in the biome, too rarely to expect
    /// [`MIN_EXPECTED`] in the world's volume of it.
    unsampled: Vec<String>,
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
    // Without a Vanilla sample of the biome every block counts as one it has. A block Vanilla's
    // sample lacks in the biome is not required there, however small the sample: Vanilla's own
    // worlds would fail otherwise.
    let sample = baseline.and_then(|b| b.biomes.get(biome));
    let in_vanilla = |block: &str| sample.is_none_or(|counts| counts.blocks.contains_key(block));
    let (in_sample, rare): (Vec<&String>, Vec<&String>) = entry
        .natural
        .keys()
        .filter(|block| !counts.blocks.contains_key(*block))
        .partition(|block| in_vanilla(block));
    // What Vanilla's rate in the biome predicts for the world's volume of it (no sample: enough).
    let chunks = ratio(counts.volume, 1) / CHUNK_VOLUME;
    let expected = |block: &str| {
        sample.map_or(f64::INFINITY, |s| {
            ratio(s.blocks.get(block).copied().unwrap_or(0), 1) / s.chunks.max(f64::MIN_POSITIVE)
                * chunks
        })
    };
    let named = |block: &String| format!("{} ({:.1})", short(block), expected(block));
    let (missing, unsampled): (Vec<&String>, Vec<&String>) = in_sample
        .into_iter()
        .partition(|block| expected(block) >= MIN_EXPECTED);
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
        missing: missing.into_iter().map(named).collect(),
        unsampled: unsampled.into_iter().map(named).collect(),
        rare: short_all(rare),
        from_elsewhere,
    }
}

/// The head of the biome table.
const BIOME_TABLE: &str = "## Biomes\n\n*Share*: of the world's volume. *Nearest*: blocks from spawn to the \
     nearest chunk with the biome. *Missing*: not found although Vanilla's rate in the biome \
     predicts at least 10 in its volume here (the number expected in brackets below). \
     *Too little sampled*: Vanilla has it there, but too rarely to expect 10 in this volume.\n\n\
     | Biome | Volume (chunks) | Share | Nearest | Natural found | Missing | Too little sampled \
     | Missing, rare | From elsewhere |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|\n";

/// Writes the report; returns it with its totals.
pub(crate) fn render(
    scan: &Scan,
    inventory: &Inventory,
    baseline: Option<&Baseline>,
    rules: OreRules,
    world: &str,
) -> (String, Totals) {
    let mut totals = Totals::default();
    let mut table = String::from(BIOME_TABLE);
    let world_volume: u64 = scan.biomes.values().map(|counts| counts.volume).sum();
    let mut details = String::new();
    for (biome, entry) in &inventory.biomes {
        let Some(counts) = scan.biomes.get(biome) else {
            totals.missing_biomes += 1;
            let _ = writeln!(
                table,
                "| {} | 0 | 0 % | – | – | not in world | – | – | – |",
                short(biome)
            );
            continue;
        };
        let result = check(biome, entry, counts, baseline);
        totals.missing_blocks += result.missing.len();
        totals.unsampled += result.unsampled.len();
        totals.missing_rare += result.rare.len();
        let found =
            entry.natural.len() - result.missing.len() - result.unsampled.len() - result.rare.len();
        let _ = writeln!(
            table,
            "| {} | {:.1} | {:.2} % | {:.0} | {found}/{} | {} | {} | {} | {} |",
            short(biome),
            ratio(counts.volume, 1) / CHUNK_VOLUME,
            ratio(counts.volume, world_volume) * 100.0,
            counts.nearest(),
            entry.natural.len(),
            result.missing.len(),
            result.unsampled.len(),
            result.rare.len(),
            result.from_elsewhere.len(),
        );
        if !(result.missing.is_empty()
            && result.unsampled.is_empty()
            && result.rare.is_empty()
            && result.from_elsewhere.is_empty())
        {
            let _ = writeln!(details, "### {}\n", short(biome));
            list(&mut details, "Missing (expected)", &result.missing);
            list(
                &mut details,
                "Too little sampled (expected)",
                &result.unsampled,
            );
            list(&mut details, "Missing, rare", &result.rare);
            list(&mut details, "From elsewhere", &result.from_elsewhere);
            details.push('\n');
        }
    }
    for biome in scan.biomes.keys() {
        if !inventory.biomes.contains_key(biome) {
            let _ = writeln!(table, "| {biome} (not in inventory) | | | | | | | | |");
        }
    }
    let unknown = unknown_blocks(scan, inventory);
    totals.unknown_blocks = unknown.len();
    let checks = checks(scan, inventory, baseline, rules, &mut totals);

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
    out.push_str(&checks);
    let _ = write!(
        out,
        "**Summary:** {} of {} biomes in the world. Natural blocks not found in their biome: \
         {} that Vanilla has there (*missing*), {} that Vanilla has there too rarely to expect \
         here (*too little sampled*), {} that the Vanilla sample lacks there too \
         (*missing, rare*; see the baseline's volume of the biome). {} blocks of the world are in no biome of the inventory.\n\n\
         *From elsewhere*: found in a biome, neither natural nor from its structures there \
         (features and structures reaching over a biome border, or gaps of the inventory).\n\n",
        inventory.biomes.len() - totals.missing_biomes,
        inventory.biomes.len(),
        totals.missing_blocks,
        totals.unsampled,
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

/// The check lines: every biome, every natural block, every ore, the diamond rule, trees.
fn checks(
    scan: &Scan,
    inventory: &Inventory,
    baseline: Option<&Baseline>,
    rules: OreRules,
    totals: &mut Totals,
) -> String {
    let mut checks = String::from("## Checks\n\n");
    check_line(
        &mut checks,
        "Biomes",
        totals.missing_biomes == 0,
        &format!(
            "{} of {} Vanilla biomes in the world",
            inventory.biomes.len() - totals.missing_biomes,
            inventory.biomes.len()
        ),
    );
    check_line(
        &mut checks,
        "Natural blocks per biome",
        totals.missing_blocks == 0,
        &format!(
            "{} missing that Vanilla has there; not counted: {} Vanilla has there too rarely to \
             expect 10 in this world, {} the Vanilla sample lacks too",
            totals.missing_blocks, totals.unsampled, totals.missing_rare
        ),
    );
    if let Some(baseline) = baseline {
        ore_rules(&mut checks, scan, baseline, rules, totals);
        trees(&mut checks, scan, baseline, totals);
    }
    checks.push('\n');
    checks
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
        "## Ores\n\nBlocks per chunk (16 × 16 × 384) and per million blocks, the heights they were found \
         at, and the ratio to the Vanilla baseline.\n\n\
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

/// Checks that no ore of the baseline is missing and that diamonds stay at most
/// `rules.diamond_max` of Vanilla's rate, and writes both as check lines.
fn ore_rules(
    out: &mut String,
    scan: &Scan,
    baseline: &Baseline,
    rules: OreRules,
    totals: &mut Totals,
) {
    let chunks = ratio(scan.chunks, 1);
    let mut missing = Vec::new();
    let mut too_few_chunks = Vec::new();
    for (block, vanilla) in &baseline.ores {
        if scan
            .ores
            .get(block)
            .is_some_and(|rows| rows.values().any(|&n| n > 0))
        {
            continue;
        }
        if vanilla.per_chunk * chunks >= MIN_EXPECTED {
            missing.push(short(block));
        } else {
            too_few_chunks.push(short(block));
        }
    }
    totals.missing_ores = missing.len();
    let diamonds: u64 = DIAMONDS
        .iter()
        .filter_map(|block| scan.ores.get(*block))
        .flat_map(BTreeMap::values)
        .sum();
    let vanilla: f64 = DIAMONDS
        .iter()
        .filter_map(|block| baseline.ores.get(*block))
        .map(|count| count.per_chunk)
        .sum();
    let diamond_ratio = if vanilla > 0.0 {
        ratio(diamonds, scan.chunks) / vanilla
    } else {
        0.0
    };
    totals.diamond_ratio = Some(diamond_ratio);
    totals.too_many_diamonds = diamond_ratio > rules.diamond_max;
    check_line(
        out,
        "Diamonds",
        !totals.too_many_diamonds,
        &format!(
            "{diamond_ratio:.2} × Vanilla per chunk (rule: at most {:.2} ×)",
            rules.diamond_max
        ),
    );
    let mut detail = if missing.is_empty() {
        format!("all {} found", baseline.ores.len() - too_few_chunks.len())
    } else {
        format!("missing: {}", missing.join(", "))
    };
    if !too_few_chunks.is_empty() {
        let _ = write!(
            detail,
            "; world too small to expect {} (not counted)",
            too_few_chunks.join(", ")
        );
    }
    check_line(out, "Every Vanilla ore", missing.is_empty(), &detail);
}

/// Checks that the world's biomes have at least [`MIN_LEAVES`] of the leaves Vanilla's rates in
/// them predict, and writes it as a check line: trees come from the generator's populate step,
/// so a step that writes nothing fails here even where every leaf block is found somewhere.
fn trees(out: &mut String, scan: &Scan, baseline: &Baseline, totals: &mut Totals) {
    let leaves = |blocks: &BTreeMap<String, u64>| -> u64 {
        blocks
            .iter()
            .filter(|(block, _)| block.ends_with("_leaves"))
            .map(|(_, &count)| count)
            .sum()
    };
    let (mut found, mut expected) = (0, 0.0);
    for (biome, counts) in &scan.biomes {
        if let Some(sample) = baseline.biomes.get(biome) {
            let per_chunk = ratio(leaves(&sample.blocks), 1) / sample.chunks.max(f64::MIN_POSITIVE);
            expected += per_chunk * ratio(counts.volume, 1) / CHUNK_VOLUME;
            found += leaves(&counts.blocks);
        }
    }
    let share = if expected > 0.0 {
        ratio(found, 1) / expected
    } else {
        0.0
    };
    let detail = if expected >= MIN_EXPECTED {
        totals.too_few_leaves = share < MIN_LEAVES;
        format!(
            "leaves {share:.2} × what Vanilla has in the world's biomes (rule: at least {MIN_LEAVES:.2} ×)"
        )
    } else {
        String::from("world too small to expect leaves (not counted)")
    };
    check_line(out, "Trees", !totals.too_few_leaves, &detail);
}

/// One line of the checks: `- <name>: pass|FAIL — <detail>`.
fn check_line(out: &mut String, name: &str, pass: bool, detail: &str) {
    let verdict = if pass { "pass" } else { "FAIL" };
    let _ = writeln!(out, "- {name}: {verdict} — {detail}");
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
