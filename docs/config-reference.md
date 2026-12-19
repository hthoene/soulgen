# SoulGen configuration reference

Generated from the doc comments of the configuration types (`soulgen_world::config::schema`);
do not edit. Regenerate with `SOULGEN_BLESS=1 cargo test -p soulgen-world reference`.

A world chooses a preset with `generator = "plugin:soulgen:<preset>"` (without `:<preset>`:
`default`). Its configuration is layered: built-in defaults, then the built-in preset of that
name, then the server's file `plugins/soulgen/<dimension>/presets/<preset>.toml` (`<dimension>`:
`overworld`). A file names only what it changes; unknown keys and values out of range refuse
the world with every problem listed.

When a world is created, its effective configuration is pinned to
`plugins/soulgen/<dimension>/worlds/<world>.toml` and used from then on, so editing a preset never cuts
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

## `[rivers]`

Rivers and lakes: where rivers begin, how wide and deep they grow, how deep their valleys
cut into the land, and which depressions hold lakes. Every river flows downhill into the
sea or a lake.

### `rivers.enabled`

Whether rivers and lakes are generated; without them water stands at sea level only.

Type `bool`, default `true`.

### `rivers.lattice_spacing_blocks`

Spacing of the drainage lattice, in blocks: smaller lets river courses follow the land
more closely and costs memory and time per continent (with its square).

Type `u32`, default `64`, range `32..=256`.

### `rivers.source_area_km2`

Catchment at which streams begin, in km² (1 km² = 1 000 000 square blocks) at average
rainfall: smaller gives more and longer streams. Wet climates need less, dry ones more.

Type `f64`, default `0.15`, range `0.02..=50.0`.

### `rivers.big_river_area_km2`

Catchment at which a river reaches its full width and depth, in km².

Type `f64`, default `6.0`, range `0.1..=1000.0`.

### `rivers.min_width_blocks`

Width of a stream where it begins, in blocks.

Type `f64`, default `2.0`, range `1.0..=16.0`.

### `rivers.max_width_blocks`

Width of a big river, in blocks.

Type `f64`, default `40.0`, range `2.0..=60.0`.

### `rivers.min_depth_blocks`

Depth of a stream where it begins, in blocks.

Type `f64`, default `2.0`, range `1.0..=8.0`.

### `rivers.max_depth_blocks`

Depth of a big river's middle, in blocks.

Type `f64`, default `12.0`, range `1.0..=24.0`.

### `rivers.erosion`

How strongly rivers cut into the land: 0 lets them run on the surface, 2 carves deep
valleys far inland.

Type `f64`, default `0.6`, range `0.0..=4.0`.

### `rivers.max_incision_blocks`

The deepest a river valley cuts into the land, in blocks.

Type `f64`, default `40.0`, range `0.0..=120.0`.

### `rivers.valley_slope`

Steepness of valley walls: blocks they rise per block away from the river. Big rivers
get a flat floodplain as wide as the river on each side first.

Type `f64`, default `0.8`, range `0.1..=4.0`.

### `rivers.valley_width_blocks`

The farthest a valley reaches from its river, in blocks; beyond it the land is
untouched, so deep valleys in high land get steeper walls near this distance.

Type `f64`, default `160.0`, range `16.0..=384.0`.

### `rivers.waterfall_drop_blocks`

Drop of the water along one reach of the river lattice above which it falls as a
waterfall, in blocks.

Type `f64`, default `6.0`, range `1.0..=64.0`.

### `rivers.min_lake_depth_blocks`

Shallowest lake, in blocks: shallower depressions are cut open and drain.

Type `f64`, default `5.0`, range `0.0..=16.0`.

### `rivers.min_lake_area_km2`

Smallest lake, in km²: smaller depressions are cut open and drain.

Type `f64`, default `0.2`, range `0.0..=100.0`.

### `rivers.max_breach_blocks`

The deepest cut that opens a depression, in blocks: deeper ones stay lakes however
small they are.

Type `f64`, default `24.0`, range `0.0..=120.0`.

### `rivers.cached_plans`

Drainage plans of continents kept in memory, each up to about 1 MiB (360 KiB for a
default continent).

Type `u32`, default `8`, range `1..=64`.

## `[trees]`

Trees: SoulGen's own trees of every Vanilla tree type, in place of Vanilla's.

### `trees.enabled`

Whether SoulGen grows its trees. Off: Vanilla's trees grow as usual.

Type `bool`, default `true`.

### `trees.vanilla`

Whether Vanilla's trees grow as well (`false`: SoulGen's trees replace them).

Type `bool`, default `false`.

### `trees.density`

Factor on every species' density: 0.5 halves every forest, 2 doubles it.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `trees.giants`

Share of tree sites that are giant sites: an exceptional giant, or an old tree, in a
small clearing (no other tree within about 4 blocks).

Type `f64`, default `0.035`, range `0.0..=0.5`.

### `trees.max_slope`

Steepest ground a tree stands on: the largest height difference, in blocks, between
the ground at the trunk and 2 blocks beside it.

Type `i32`, default `3`, range `0..=16`.

### `trees.oak`

Oaks: round crowns on spreading branches, broad old giants; fallen trunks.

Table (`SpeciesOptions`).

### `trees.oak.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.oak.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.oak.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.oak.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.oak.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.oak.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.oak.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.birch`

Birches: slender white trunks with narrow, airy crowns.

Table (`SpeciesOptions`).

### `trees.birch.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.birch.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.birch.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.birch.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.birch.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.birch.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.birch.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.birch.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.spruce`

Spruces and pines: conical crowns in tiers, bare-trunked pines, 2×2 giants.

Table (`SpeciesOptions`).

### `trees.spruce.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.spruce.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.spruce.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.spruce.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.spruce.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.spruce.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.spruce.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.spruce.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.jungle`

Jungle trees: emergent 2×2 giants with buttresses and long vines, crowns with cocoa,
bushes in the understory.

Table (`SpeciesOptions`).

### `trees.jungle.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.jungle.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.jungle.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.jungle.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.jungle.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.jungle.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.jungle.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.jungle.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.acacia`

Acacias: leaning, forking trunks with flat umbrella crowns.

Table (`SpeciesOptions`).

### `trees.acacia.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.acacia.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.acacia.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.acacia.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.acacia.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.acacia.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.acacia.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.acacia.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.dark_oak`

Dark oaks: thick, low trunks under dense domed crowns.

Table (`SpeciesOptions`).

### `trees.dark_oak.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.dark_oak.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.dark_oak.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.dark_oak.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.dark_oak.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.dark_oak.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.dark_oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.dark_oak.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.mangrove`

Mangroves: arching prop roots in mud and water, hanging propagules, moss.

Table (`SpeciesOptions`).

### `trees.mangrove.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.mangrove.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.mangrove.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.mangrove.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.mangrove.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.mangrove.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.mangrove.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.mangrove.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.cherry`

Cherries: curving branches with wide pink crowns.

Table (`SpeciesOptions`).

### `trees.cherry.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.cherry.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.cherry.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.cherry.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.cherry.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.cherry.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.cherry.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.cherry.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.pale_oak`

Pale oaks: gnarled trunks hung with pale moss, now and then a creaking heart.

Table (`SpeciesOptions`).

### `trees.pale_oak.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.pale_oak.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.pale_oak.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.pale_oak.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.pale_oak.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.pale_oak.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.pale_oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.pale_oak.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.azalea`

Azaleas: small bent trees above lush caves, their roots reaching down into the cave.

Table (`SpeciesOptions`).

### `trees.azalea.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.azalea.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.azalea.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.azalea.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.azalea.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.azalea.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.azalea.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.azalea.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.poplar`

Poplars: tall columns of yellow, orange or red leaves with shelf mushrooms.

Table (`SpeciesOptions`).

### `trees.poplar.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.poplar.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.poplar.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.poplar.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.poplar.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.poplar.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.poplar.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.poplar.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `trees.huge_mushroom`

Huge mushrooms: red domes and brown flat caps in dark forests.

Table (`SpeciesOptions`).

### `trees.huge_mushroom.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.huge_mushroom.biomes`

The biomes it grows in, with their densities.

Table (`Vec<BiomeDensity>`).

### `trees.huge_mushroom.biomes[].biome`

The biome, e.g. `minecraft:forest`. A cave biome (`minecraft:lush_caves`) counts for
the ground above it.

Type `String`, default `""`.

### `trees.huge_mushroom.biomes[].trees_per_chunk`

Trees of the species per chunk (16 × 16 blocks) in that biome where the ground lets
them grow. All species of a biome together grow at most 16 per chunk.

Type `f64`, default `1.0`, range `0.0..=16.0`.

### `trees.huge_mushroom.min_height`

Height of the youngest trees, in blocks (trunk and crown).

Type `i32`, default `5`, range `2..=48`.

### `trees.huge_mushroom.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `12`, range `2..=48`.

### `trees.huge_mushroom.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.huge_mushroom.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.
