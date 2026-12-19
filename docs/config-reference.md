# SoulGen configuration reference

Generated from the doc comments of the configuration types (`soulgen_world::config::schema`);
do not edit. Regenerate with `SOULGEN_BLESS=1 cargo test -p soulgen-world reference`.

A world chooses a preset with `generator = "plugin:soulgen:<preset>"` (without `:<preset>`:
`default`). Its configuration is layered: built-in defaults, then the built-in preset of that
name, then the server's file `plugins/soulgen/presets/<preset>.toml`. A file names only what it
changes; unknown keys and values out of range refuse the world with every problem listed.

When a world is created, its effective configuration is pinned to
`plugins/soulgen/worlds/<world>.toml` and used from then on, so editing a preset never cuts
seams into existing worlds. Delete that file to re-pin the world to its preset (new chunks may
then not match old ones).

Top level: `version` (`u32`, default `1`): the format version; files may leave it out.

Built-in presets: `default`.

## `[continents]`

Continents and oceans: how large continents are, how ragged their coasts, how wide and
deep the seas around them, and how often islands rise from the deep ocean.

### `continents.cell_size_blocks`

Spacing of the continent cells, in blocks. Each cell holds one continent, an
archipelago or open ocean: larger cells give larger continents and wider oceans.

Type `u32`, default `8192`, range `2048..=32768`.

### `continents.continent_share`

Share of the cells holding a continent.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `continents.archipelago_share`

Share of the cells holding an archipelago; the cells neither continent nor
archipelago are open ocean. Together with `continent_share` at most 1.

Type `f64`, default `0.2`, range `0.0..=1.0`.

### `continents.continent_size`

How much of its cell a continent fills: 0.5 leaves about as much ocean as land
between two continents.

Type `f64`, default `0.62`, range `0.3..=0.72`.

### `continents.coast_roughness`

How ragged coasts are: 0 gives smooth round coasts, 2 deep bays, long peninsulas
and many islands off the coast.

Type `f64`, default `1.0`, range `0.0..=2.0`.

### `continents.shelf_width_blocks`

Mean width of the continental shelf, the shallow sea along coasts, in blocks. It
varies between half and one and a half times this.

Type `u32`, default `600`, range `0..=2000`.

### `continents.shelf_depth_blocks`

Depth of the water at the shelf's outer edge, in blocks.

Type `u32`, default `22`, range `4..=40`.

### `continents.deep_ocean_depth_blocks`

Depth of the deep ocean floor below sea level, in blocks; at least
`shelf_depth_blocks` + 5.

Type `u32`, default `46`, range `20..=90`.

### `continents.trench_depth_blocks`

How much deeper trenches cut into the deep ocean floor, in blocks; with
`deep_ocean_depth_blocks` at most 120.

Type `u32`, default `26`, range `0..=60`.

### `continents.seamount_chance`

Chance of a seamount in each 2048-block cell; only those in the deep ocean rise.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `continents.volcanic_island_chance`

Chance that a seamount breaks the surface as a volcanic island.

Type `f64`, default `0.25`, range `0.0..=1.0`.

### `continents.mushroom_island_chance`

Chance of a mushroom island in each 4096-block cell; only cells whose spot lies far
out in the deep ocean get one.

Type `f64`, default `0.2`, range `0.0..=1.0`.

## `[climate]`

Climate: temperature, humidity and the other inputs from which Vanilla's biome table
chooses each biome, and how large biomes are.

### `climate.biome_scale`

How much larger biomes are than Vanilla's, as a factor of their width: 1 gives
Vanilla's sizes, 3 biomes three times as wide (nine times the area). The nearest
biome of each kind is about this factor farther away than in Vanilla.

Type `f64`, default `3.0`, range `0.5..=8.0`.

## `[landforms]`

Landforms: the shapes of land and how they merge. Where each one grows follows the
climate (erosion, ridges, temperature, humidity), so the ground fits the biome above it.

### `landforms.scale`

Horizontal size of every landform's shapes (hills, ranges, mesas, canyons, towers),
as a factor: 2 makes them twice as wide. Where landforms grow follows the climate.

Type `f64`, default `1.0`, range `0.25..=4.0`.

### `landforms.relief`

Height of every landform's shapes, as a factor: 0.5 halves every hill and mountain,
1.5 exaggerates them.

Type `f64`, default `1.0`, range `0.0..=2.0`.

### `landforms.blend`

How softly neighbouring landforms merge: 0 gives the narrowest transitions, 1 the
widest and gentlest.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `landforms.max_height`

Highest ground Y. Shapes reaching above 80 blocks below it are compressed softly, so
peaks round off under it instead of being cut flat.

Type `i32`, default `300`, range `160..=316`.

### `landforms.plains`

Plains: wide, gently rolling lowland where erosion is high; the uneven sea floor.

Table (`PlainsOptions`).

### `landforms.plains.enabled`

Whether plains grow; without them coasts and the sea floor take the neighbouring
landforms' shapes.

Type `bool`, default `true`.

### `landforms.plains.share`

How much ground plains claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.plains.height_blocks`

Height of the gentle swells, in blocks.

Type `f64`, default `12.0`, range `0.0..=48.0`.

### `landforms.hills`

Hills: rolling hill country between plains and mountains.

Table (`HillsOptions`).

### `landforms.hills.enabled`

Whether hills grow.

Type `bool`, default `true`.

### `landforms.hills.share`

How much ground hills claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.hills.height_blocks`

Height of the highest hills above their valleys, in blocks.

Type `f64`, default `40.0`, range `4.0..=120.0`.

### `landforms.hills.size_blocks`

Distance between neighbouring hilltops, in blocks.

Type `f64`, default `280.0`, range `64.0..=2048.0`.

### `landforms.mountains`

Mountains: ridged ranges where erosion is low, highest where the ridges input peaks.

Table (`MountainsOptions`).

### `landforms.mountains.enabled`

Whether mountains grow.

Type `bool`, default `true`.

### `landforms.mountains.share`

How much ground mountains claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.mountains.height_blocks`

Height of the highest summits above the land around the range, in blocks.

Type `f64`, default `210.0`, range `16.0..=280.0`.

### `landforms.mountains.size_blocks`

Distance between neighbouring ridges, in blocks.

Type `f64`, default `760.0`, range `128.0..=4096.0`.

### `landforms.plateaus`

Plateaus: tablelands with flat tops and cliff edges, in steps.

Table (`PlateausOptions`).

### `landforms.plateaus.enabled`

Whether plateaus grow.

Type `bool`, default `true`.

### `landforms.plateaus.share`

How much ground plateaus claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.plateaus.height_blocks`

Height of the highest tableland above the land around it, in blocks.

Type `f64`, default `64.0`, range `8.0..=180.0`.

### `landforms.plateaus.steps`

Cliff steps from the lowland to the highest tableland.

Type `u32`, default `2`, range `1..=6`.

### `landforms.plateaus.size_blocks`

Width of a tableland, in blocks.

Type `f64`, default `900.0`, range `128.0..=4096.0`.

### `landforms.mesas`

Mesas: terraced buttes and mesas of hot, dry land (badlands).

Table (`MesasOptions`).

### `landforms.mesas.enabled`

Whether mesas grow.

Type `bool`, default `true`.

### `landforms.mesas.share`

How much ground mesas claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.mesas.height_blocks`

Height of the highest mesas above the desert floor, in blocks.

Type `f64`, default `60.0`, range `8.0..=160.0`.

### `landforms.mesas.terrace_blocks`

Height of one terrace, in blocks.

Type `f64`, default `9.0`, range `3.0..=40.0`.

### `landforms.mesas.size_blocks`

Distance between neighbouring mesas, in blocks.

Type `f64`, default `420.0`, range `64.0..=2048.0`.

### `landforms.canyons`

Canyons: raised land cut by deep, winding gorges with stepped walls, in warm, dry land.

Table (`CanyonsOptions`).

### `landforms.canyons.enabled`

Whether canyons grow.

Type `bool`, default `true`.

### `landforms.canyons.share`

How much ground canyons claim from their neighbours, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.canyons.depth_blocks`

Depth of the main canyons below the table they cut, in blocks.

Type `f64`, default `60.0`, range `8.0..=160.0`.

### `landforms.canyons.width_blocks`

Width of the main canyons at the top, in blocks.

Type `f64`, default `90.0`, range `16.0..=400.0`.

### `landforms.karst`

Tower karst: an exaggerated form of steep limestone towers rising out of warm, humid
lowland (jungle).

Table (`KarstOptions`).

### `landforms.karst.enabled`

Whether tower karst grows.

Type `bool`, default `true`.

### `landforms.karst.share`

How much ground tower karst claims from its neighbours, as a factor on its weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.karst.height_blocks`

Height of the tallest towers above the lowland, in blocks.

Type `f64`, default `80.0`, range `16.0..=180.0`.

### `landforms.karst.spacing_blocks`

Distance between neighbouring towers, in blocks.

Type `f64`, default `64.0`, range `24.0..=256.0`.

### `landforms.karst.density`

Share of places between 0 and 1 that hold a tower.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `landforms.great_peaks`

Great peaks: an exaggerated form of the highest mountains, far inland where erosion
is lowest and the ridges input peaks.

Table (`GreatPeaksOptions`).

### `landforms.great_peaks.enabled`

Whether great peaks grow; without them the mountains are the highest land.

Type `bool`, default `true`.

### `landforms.great_peaks.share`

How much ground great peaks claim from the mountains, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.great_peaks.height_blocks`

Height of the highest summits above the land around them, in blocks (the ground
stays under `landforms.max_height`).

Type `f64`, default `230.0`, range `64.0..=300.0`.

### `landforms.great_peaks.size_blocks`

Distance between neighbouring summits, in blocks.

Type `f64`, default `1100.0`, range `256.0..=4096.0`.

## `[ores]`

Ores: how often the features step places each ore's Vanilla ore features, as a factor of
Vanilla's (1 is Vanilla, 0.5 half as many). Ore veins in the terrain (large iron and
copper veins) and loot are not changed. No ore can be switched off: every ore stays
findable.

### `ores.coal`

Coal ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.copper`

Copper ore, including the large copper ore of dripstone caves.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.iron`

Iron ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.gold`

Gold ore, including the extra gold of badlands.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.redstone`

Redstone ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.lapis`

Lapis lazuli ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.diamond`

Diamond ore: half of Vanilla's by default, so wealth does not come easy.

Type `f64`, default `0.5`, range `0.1..=10.0`.

### `ores.emerald`

Emerald ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.quartz`

Nether quartz ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.nether_gold`

Nether gold ore.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.ancient_debris`

Ancient debris.

Type `f64`, default `1.0`, range `0.1..=10.0`.

## `[features]`

Features: rules for any of the built-in placed features, applied after `[ores]` and
SoulGen's own rules (which they override). Skipping a feature can make a block
unobtainable; the defaults never do.

### `features.rules`

The rules, in order: a later rule overrides an earlier one for the features both
name.

Table (`Vec<FeatureRuleConfig>`).

### `features.rules[].feature`

A placed feature key as the biomes list it (`minecraft:trees_plains`) or `#` and a
tag of them. An unknown one stops the world from starting.

Type `String`, default `""`.

### `features.rules[].scale`

How often it is placed, as a factor of Vanilla's: 0 skips it, 1 is Vanilla's, 0.5
places each with probability one half.

Type `f64`, default `1.0`, range `0.0..=64.0`.
