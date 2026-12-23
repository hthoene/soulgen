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

Built-in presets: `default`, `calm`, `vanilla_caves`.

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
Vanilla's sizes, 2 biomes twice as wide (four times the area). The nearest
biome of each kind is about this factor farther away than in Vanilla.

Type `f64`, default `2.0`, range `0.5..=12.0`.

### `climate.glades`

Share of 640-block cells that hold a sub-biome glade: a rounded patch, about 150 to
300 blocks across, of a neighbouring biome inside a large one (a flower forest in a
forest, plains or a meadow in a taiga, a cherry grove in wooded hills). A cell holds
none where no glade fits inside one biome, away from its borders, or where its biome
has no glades. 0 turns them off.

Type `f64`, default `1.0`, range `0.0..=1.0`.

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

Type `f64`, default `18.0`, range `0.0..=48.0`.

### `landforms.plains.downs_blocks`

Height of the rolling downs that break up the plains in places, in blocks; 0 keeps
every plain gentle.

Type `f64`, default `52.0`, range `0.0..=96.0`.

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

Type `f64`, default `100.0`, range `4.0..=160.0`.

### `landforms.hills.size_blocks`

Distance between neighbouring hilltops, in blocks.

Type `f64`, default `240.0`, range `64.0..=2048.0`.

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

### `landforms.mountains.aretes`

How sharp the crests are: 0 rounds them off, 1 makes knife-edged arêtes with horns
where two ridges meet.

Type `f64`, default `0.8`, range `0.0..=1.0`.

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

Type `f64`, default `96.0`, range `8.0..=180.0`.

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

Type `f64`, default `84.0`, range `8.0..=160.0`.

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

Type `f64`, default `80.0`, range `8.0..=160.0`.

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

Type `f64`, default `100.0`, range `16.0..=180.0`.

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

### `landforms.escarpments`

Escarpments: long cliff steps where plains meet hill country, the land rising gently
behind each scarp.

Table (`EscarpmentsOptions`).

### `landforms.escarpments.enabled`

Whether escarpments grow.

Type `bool`, default `true`.

### `landforms.escarpments.share`

How much ground escarpments claim from plains and hills, as a factor on their weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.escarpments.step_blocks`

Height of one step (a scarp and the rise behind it), in blocks.

Type `f64`, default `48.0`, range `8.0..=96.0`.

### `landforms.escarpments.scarp`

Share of a step that is the steep scarp; the rest rises gently behind it.

Type `f64`, default `0.75`, range `0.2..=1.0`.

### `landforms.escarpments.scarp_blocks`

Width of a scarp, in blocks: narrow ones are cliff bands of bare rock, wide ones
grassy slopes.

Type `f64`, default `10.0`, range `4.0..=64.0`.

### `landforms.escarpments.size_blocks`

Distance between neighbouring scarps, in blocks.

Type `f64`, default `1400.0`, range `256.0..=4096.0`.

### `landforms.tepuis`

Tepuis: an exaggerated form of table mountains, sheer-walled and flat-topped,
standing alone over the hills and plains of warm land (jungles, savannas).

Table (`TepuisOptions`).

### `landforms.tepuis.enabled`

Whether tepuis grow.

Type `bool`, default `true`.

### `landforms.tepuis.height_blocks`

Height of the tallest tepuis' tops above the land around them, in blocks. Tepuis
over flat land and near their region's edge stay lower.

Type `f64`, default `64.0`, range `16.0..=160.0`.

### `landforms.tepuis.spacing_blocks`

Distance between neighbouring tepuis, in blocks.

Type `f64`, default `800.0`, range `256.0..=4096.0`.

### `landforms.tepuis.density`

Share of places between 0 and 1 that hold a tepui.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `landforms.dunes`

Dune seas: long sand dunes with steep slip faces, aligned by the wind, in the
flat land of hot, dry deserts.

Table (`DunesOptions`).

### `landforms.dunes.enabled`

Whether dune seas grow.

Type `bool`, default `true`.

### `landforms.dunes.share`

How much ground dune seas claim from the plains of hot deserts, as a factor on their
weight.

Type `f64`, default `1.0`, range `0.0..=8.0`.

### `landforms.dunes.height_blocks`

Height of the tallest dunes above the corridors between them, in blocks.

Type `f64`, default `30.0`, range `4.0..=64.0`.

### `landforms.dunes.spacing_blocks`

Distance between neighbouring dune crests, in blocks.

Type `f64`, default `150.0`, range `32.0..=1024.0`.

### `landforms.cliff_faces`

Cliff faces: the rock of every landform's steep walls broken up into buttresses,
gullies, ledges and slumps, with ledge paths down some of them.

Table (`CliffFacesOptions`).

### `landforms.cliff_faces.enabled`

Whether cliff faces are broken up at all.

Type `bool`, default `true`.

### `landforms.cliff_faces.relief`

How far buttresses, gullies and ledges reach out of and into a wall, as a factor:
0 leaves the faces as smooth as the terrain makes them.

Type `f64`, default `1.0`, range `0.0..=1.5`.

### `landforms.cliff_faces.paths`

Share of the cliffs, `0..=1`, in stretches of a few hundred blocks, that ledge paths
cross: shelves with headroom running across the face, ways down for players.

Type `f64`, default `0.35`, range `0.0..=1.0`.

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

### `rivers.plunge_pool_depth_blocks`

How deep the plunge pool below a waterfall gets at most, blocks below the river's
bed: 40 % of the fall's height, at least 2.

Type `f64`, default `8.0`, range `0.0..=24.0`.

### `rivers.cascades`

Share of waterfalls dropping at least two steps that step down as terraced cascades,
a pool below each fall, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `rivers.cascade_step_blocks`

Height of each fall of a terraced cascade, in blocks.

Type `f64`, default `4.0`, range `2.0..=32.0`.

### `rivers.hanging_valleys`

Share of streams joining a much bigger river that keep their height: hanging valleys
whose water falls into the main valley, `0..=1`.

Type `f64`, default `0.4`, range `0.0..=1.0`.

### `rivers.river_islands`

Share of calm reaches of wide rivers that flow around an island, `0..=1`.

Type `f64`, default `0.2`, range `0.0..=1.0`.

### `rivers.braided`

Share of stretches of rivers on moderate slopes (below mountains) that braid into
channels between gravel bars, `0..=1`.

Type `f64`, default `0.25`, range `0.0..=1.0`.

### `rivers.oxbows`

Share of wide meander bends with an oxbow lake beside them, `0..=1`.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `rivers.deltas`

Share of big rivers reaching the sea over low land that fan out into a delta, `0..=1`.

Type `f64`, default `0.7`, range `0.0..=1.0`.

### `rivers.meander`

How much rivers meander on flat land: 0 keeps their courses smooth, 1 swings them
sideways by up to twice their width (a quarter of a lattice spacing at most).

Type `f64`, default `0.8`, range `0.0..=1.0`.

### `rivers.estuary_widening`

How much wider a river gets where it meets the sea, as a share of its width: its
estuary.

Type `f64`, default `1.5`, range `0.0..=4.0`.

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

Drainage plans of continents kept in memory, about 25 KiB each. At least 64 are kept: a
new world's start asks for about 50, and plans thrown away are computed again.

Type `u32`, default `64`, range `1..=1024`.

## `[lakes]`

Lakes in closed basins at their own level, beside the drainage's lakes (`[rivers]`):
ponds, mountain tarns, kettle lakes in lake districts and crater lakes. Each spacing is
the mean distance between basins of the kind where they are most common; regions vary.

### `lakes.enabled`

Whether basins are generated.

Type `bool`, default `true`.

### `lakes.pond_spacing_blocks`

Mean distance between ponds in wet land, blocks; dry land has fewer, swamps more.

Type `u32`, default `96`, range `48..=2048`.

### `lakes.tarn_spacing_blocks`

Mean distance between tarns in high land, blocks.

Type `u32`, default `384`, range `128..=4096`.

### `lakes.district_spacing_blocks`

Mean distance between kettle lakes inside lake districts, blocks.

Type `u32`, default `176`, range `128..=2048`.

### `lakes.districts`

Share of cool and temperate land that lies in lake districts, `0..=1`.

Type `f64`, default `0.25`, range `0.0..=1.0`.

### `lakes.crater_spacing_blocks`

Mean distance between crater lakes, blocks.

Type `u32`, default `1280`, range `1024..=16384`.

### `lakes.cached_basins`

Basins whose ground samples are kept in memory, about 200 bytes each.

Type `u32`, default `1024`, range `64..=16384`.

## `[sites]`

Structure sites: level building ground where Vanilla's surface structures may start
(villages, outposts, mansions, temples, igloos, swamp huts, camps), blended into the
land.

### `sites.enabled`

Whether sites are shaped at all; without them structures sit on the bare terrain
as in Vanilla.

Type `bool`, default `true`.

### `sites.flatness`

How level a site's ground becomes: 0 leaves it as it is, 1 makes it flat; 0.9
keeps a gentle tenth of the land's ups and downs.

Type `f64`, default `0.9`, range `0.0..=1.0`.

### `sites.max_relief_blocks`

Height difference within a site, in blocks, up to which it is levelled fully;
above it levelling fades out and stops at twice this, so mountains stay rugged.

Type `f64`, default `48.0`, range `1.0..=256.0`.

### `sites.villages`

Villages (`minecraft:villages`): a town of up to about 80 blocks around its centre.

Table (`SiteOptions`).

### `sites.villages.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.villages.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `34`, range `2..=4096`.

### `sites.villages.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.villages.salt`

The set's `salt`.

Type `i32`, default `10387312`.

### `sites.villages.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.villages.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.villages.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.villages.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `48.0`, range `0.0..=128.0`.

### `sites.villages.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `40.0`, range `4.0..=128.0`.

### `sites.villages.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.pillager_outposts`

Pillager outposts (`minecraft:pillager_outposts`): a tower with its camp.

Table (`SiteOptions`).

### `sites.pillager_outposts.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.pillager_outposts.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `32`, range `2..=4096`.

### `sites.pillager_outposts.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.pillager_outposts.salt`

The set's `salt`.

Type `i32`, default `165745296`.

### `sites.pillager_outposts.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.pillager_outposts.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `0.2`, range `0.0..=1.0`.

### `sites.pillager_outposts.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"legacy_type_1"`.

### `sites.pillager_outposts.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `24.0`, range `0.0..=128.0`.

### `sites.pillager_outposts.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `32.0`, range `4.0..=128.0`.

### `sites.pillager_outposts.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.woodland_mansions`

Woodland mansions (`minecraft:woodland_mansions`).

Table (`SiteOptions`).

### `sites.woodland_mansions.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.woodland_mansions.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `80`, range `2..=4096`.

### `sites.woodland_mansions.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `20`, range `0..=4095`.

### `sites.woodland_mansions.salt`

The set's `salt`.

Type `i32`, default `10387319`.

### `sites.woodland_mansions.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `true`.

### `sites.woodland_mansions.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.woodland_mansions.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.woodland_mansions.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `40.0`, range `0.0..=128.0`.

### `sites.woodland_mansions.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `48.0`, range `4.0..=128.0`.

### `sites.woodland_mansions.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.desert_pyramids`

Desert pyramids (`minecraft:desert_pyramids`).

Table (`SiteOptions`).

### `sites.desert_pyramids.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.desert_pyramids.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `32`, range `2..=4096`.

### `sites.desert_pyramids.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.desert_pyramids.salt`

The set's `salt`.

Type `i32`, default `14357617`.

### `sites.desert_pyramids.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.desert_pyramids.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.desert_pyramids.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.desert_pyramids.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `20.0`, range `0.0..=128.0`.

### `sites.desert_pyramids.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `24.0`, range `4.0..=128.0`.

### `sites.desert_pyramids.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.jungle_temples`

Jungle temples (`minecraft:jungle_temples`).

Table (`SiteOptions`).

### `sites.jungle_temples.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.jungle_temples.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `32`, range `2..=4096`.

### `sites.jungle_temples.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.jungle_temples.salt`

The set's `salt`.

Type `i32`, default `14357619`.

### `sites.jungle_temples.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.jungle_temples.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.jungle_temples.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.jungle_temples.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `16.0`, range `0.0..=128.0`.

### `sites.jungle_temples.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `24.0`, range `4.0..=128.0`.

### `sites.jungle_temples.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.igloos`

Igloos (`minecraft:igloos`).

Table (`SiteOptions`).

### `sites.igloos.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.igloos.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `32`, range `2..=4096`.

### `sites.igloos.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.igloos.salt`

The set's `salt`.

Type `i32`, default `14357618`.

### `sites.igloos.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.igloos.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.igloos.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.igloos.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `10.0`, range `0.0..=128.0`.

### `sites.igloos.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `16.0`, range `4.0..=128.0`.

### `sites.igloos.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

### `sites.swamp_huts`

Swamp huts (`minecraft:swamp_huts`): they stand on stilts in the water.

Table (`SiteOptions`).

### `sites.swamp_huts.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.swamp_huts.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `32`, range `2..=4096`.

### `sites.swamp_huts.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.swamp_huts.salt`

The set's `salt`.

Type `i32`, default `14357620`.

### `sites.swamp_huts.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.swamp_huts.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.swamp_huts.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.swamp_huts.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `10.0`, range `0.0..=128.0`.

### `sites.swamp_huts.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `16.0`, range `4.0..=128.0`.

### `sites.swamp_huts.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `false`.

### `sites.abandoned_camps`

Abandoned camps (`minecraft:abandoned_camp`): a tent with its campfire.

Table (`SiteOptions`).

### `sites.abandoned_camps.enabled`

Whether sites are shaped for this structure set.

Type `bool`, default `true`.

### `sites.abandoned_camps.spacing_chunks`

The set's `spacing`: one candidate per square of this many chunks.

Type `i32`, default `37`, range `2..=4096`.

### `sites.abandoned_camps.separation_chunks`

The set's `separation`: candidates keep this many chunks from the square's far edges.

Type `i32`, default `8`, range `0..=4095`.

### `sites.abandoned_camps.salt`

The set's `salt`.

Type `i32`, default `91231127`.

### `sites.abandoned_camps.triangular`

Whether the set's `spread_type` is `triangular` (candidates gather in the middle).

Type `bool`, default `false`.

### `sites.abandoned_camps.frequency`

The set's `frequency`: share of candidates that may hold a start.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `sites.abandoned_camps.frequency_reduction`

The set's `frequency_reduction_method` (`default` or `legacy_type_1`).

Type `FrequencyReduction`, default `"default"`.

### `sites.abandoned_camps.radius_blocks`

Radius of the level ground around the start, in blocks.

Type `f64`, default `12.0`, range `0.0..=128.0`.

### `sites.abandoned_camps.blend_blocks`

Width of the ring over which the level ground blends back into the land, in blocks.

Type `f64`, default `20.0`, range `4.0..=128.0`.

### `sites.abandoned_camps.dry_land`

Whether the structure needs dry land: a site in a lake or in a basin below sea
level is raised out of the water instead of left alone (swamp huts stand in it).

Type `bool`, default `true`.

## `[fantasy]`

Fantasy: the elements beyond the realistic look, all at once.

### `fantasy.enabled`

Whether fantasy elements appear at all. Off, the world keeps its natural highlights
only (the calm preset).

Type `bool`, default `true`.

### `fantasy.intensity`

How often fantasy elements appear, as a factor on each one's frequency: 0 none, 1
as tuned, 2 twice as often.

Type `f64`, default `1.0`, range `0.0..=2.0`.

## `[wonders]`

Wonders: the sited highlights of the landscape, their tiers and their kinds. Kinds whose
shapes are still to come are off; switched on, they already keep their ground clear of
trees and rocks and show on the wonder map.

### `wonders.enabled`

Whether wonders stand at all.

Type `bool`, default `true`.

### `wonders.spawn_clearance_blocks`

Blocks every wonder's footprint keeps from the spawn; the spawn prefers a place with
a wonder in view just beyond.

Type `i32`, default `300`, range `0..=4096`.

### `wonders.structure_clearance_blocks`

Blocks every wonder's footprint keeps from the building ground of every structure
that may start there (villages, outposts, temples, ...).

Type `i32`, default `40`, range `0..=512`.

### `wonders.highlight`

Highlights: floating islands, volcanoes, giant arches, crystal fields; about one per
square kilometre.

Table (`TierOptions`).

### `wonders.highlight.enabled`

Whether wonders of this tier stand at all.

Type `bool`, default `true`.

### `wonders.highlight.cell_blocks`

Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
almost two cells apart.

Type `i32`, default `1024`, range `64..=65536`.

### `wonders.highlight.fill`

Share of cells holding a wonder in a region of average richness.

Type `f64`, default `0.8`, range `0.0..=1.0`.

### `wonders.highlight.variation`

How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
stretches to regions with a wonder in every cell.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `wonders.highlight.region_cells`

Size of the richer and quieter regions, in cells.

Type `f64`, default `5.0`, range `1.0..=64.0`.

### `wonders.highlight.cluster`

Share of wonders that bring one or two more close by (a cluster of 2 or 3).

Type `f64`, default `0.12`, range `0.0..=1.0`.

### `wonders.highlight.cluster_reach_blocks`

The farthest a wonder of a cluster stands from the first one, in blocks; below
`cell_blocks`.

Type `i32`, default `300`, range `16..=16384`.

### `wonders.legendary`

Legendary wonders: a floating archipelago, a world tree, a caldera lake; about one
per 36 km².

Table (`TierOptions`).

### `wonders.legendary.enabled`

Whether wonders of this tier stand at all.

Type `bool`, default `true`.

### `wonders.legendary.cell_blocks`

Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
almost two cells apart.

Type `i32`, default `6144`, range `64..=65536`.

### `wonders.legendary.fill`

Share of cells holding a wonder in a region of average richness.

Type `f64`, default `0.9`, range `0.0..=1.0`.

### `wonders.legendary.variation`

How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
stretches to regions with a wonder in every cell.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `wonders.legendary.region_cells`

Size of the richer and quieter regions, in cells.

Type `f64`, default `3.0`, range `1.0..=64.0`.

### `wonders.legendary.cluster`

Share of wonders that bring one or two more close by (a cluster of 2 or 3).

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `wonders.legendary.cluster_reach_blocks`

The farthest a wonder of a cluster stands from the first one, in blocks; below
`cell_blocks`.

Type `i32`, default `1024`, range `16..=16384`.

### `wonders.floating_islands`

Floating islands (fantasy, highlight): groups of islands with waterfalls above
meadows, plains and forests; size: the spread of the group.

Table (`KindOptions`).

### `wonders.floating_islands.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.floating_islands.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.floating_islands.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `60`, range `1..=4096`.

### `wonders.floating_islands.max_size`

Largest size, in blocks.

Type `i32`, default `160`, range `1..=4096`.

### `wonders.giant_arches`

Giant arches (fantasy, highlight): rock arches and natural bridges over valleys and
gorges of mesas, canyons, plateaus and mountains; size: the span.

Table (`KindOptions`).

### `wonders.giant_arches.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.giant_arches.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.giant_arches.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `wonders.giant_arches.max_size`

Largest size, in blocks.

Type `i32`, default `90`, range `1..=4096`.

### `wonders.sea_stacks`

Sea stacks (natural, highlight): pillars, sea arches and skerries off rocky coasts,
in shallow water only; size: the spread of the group.

Table (`KindOptions`).

### `wonders.sea_stacks.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.sea_stacks.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.sea_stacks.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `40`, range `1..=4096`.

### `wonders.sea_stacks.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `wonders.volcanoes`

Volcanoes (fantasy, highlight): cones with a lava crater in the mountains, never in
village biomes; size: the width of the base.

Table (`KindOptions`).

### `wonders.volcanoes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.volcanoes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `wonders.volcanoes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `160`, range `1..=4096`.

### `wonders.volcanoes.max_size`

Largest size, in blocks.

Type `i32`, default `400`, range `1..=4096`.

### `wonders.volcano_lava`

Share of volcanoes whose crater holds a lava lake; the others hold a lake of water.
Lava never flows and keeps 8 blocks from anything that burns.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `wonders.cenotes`

Cenotes (natural, highlight): open sinkholes with a clear pool in warm and mild karst,
plains and hills (jungle, savanna, forest); size: the width of the opening.

Table (`KindOptions`).

### `wonders.cenotes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.cenotes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `3.0`, range `0.0..=10.0`.

### `wonders.cenotes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `20`, range `1..=4096`.

### `wonders.cenotes.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `wonders.sea_karst`

Sea karst (fantasy, highlight): bays full of rock pillars off warm coasts; size: the
spread of the bay.

Table (`KindOptions`).

### `wonders.sea_karst.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.sea_karst.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.sea_karst.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `wonders.sea_karst.max_size`

Largest size, in blocks.

Type `i32`, default `200`, range `1..=4096`.

### `wonders.giant_trees`

Giant trees (natural, highlight): trees 30–60 blocks high with root caves in
forests; size: the height.

Table (`KindOptions`).

### `wonders.giant_trees.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.giant_trees.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.giant_trees.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `wonders.giant_trees.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `wonders.mushroom_forests`

Giant mushroom forests (fantasy, highlight): huge glowing mushrooms in dark forests
and swamps; size: the spread of the forest.

Table (`KindOptions`).

### `wonders.mushroom_forests.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.mushroom_forests.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `4.0`, range `0.0..=10.0`.

### `wonders.mushroom_forests.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `wonders.mushroom_forests.max_size`

Largest size, in blocks.

Type `i32`, default `200`, range `1..=4096`.

### `wonders.hoodoo_valleys`

Hoodoo valleys (natural, highlight): stone forests of banded hoodoos in badlands
and deserts; size: the spread of the valley.

Table (`KindOptions`).

### `wonders.hoodoo_valleys.enabled`

Whether the kind stands at all.

Type `bool`, default `false`.

### `wonders.hoodoo_valleys.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.hoodoo_valleys.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `wonders.hoodoo_valleys.max_size`

Largest size, in blocks.

Type `i32`, default `200`, range `1..=4096`.

### `wonders.crystal_fields`

Crystal fields (fantasy, highlight): hollows with amethyst spires on calcite and
tuff, geodes cut open and a crystal grotto in the hillside beside them, in hills and
mountains; size: the width of the hollow.

Table (`KindOptions`).

### `wonders.crystal_fields.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.crystal_fields.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.crystal_fields.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `wonders.crystal_fields.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `wonders.glowing_lakes`

Glowing lakes (fantasy, highlight): lakes of humid land glowing at night with sea
pickles and glow lichen on their bed and shroomlight in their banks; size: the width
of the glowing part.

Table (`KindOptions`).

### `wonders.glowing_lakes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.glowing_lakes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.5`, range `0.0..=10.0`.

### `wonders.glowing_lakes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `wonders.glowing_lakes.max_size`

Largest size, in blocks.

Type `i32`, default `80`, range `1..=4096`.

### `wonders.hot_springs`

Hot springs (fantasy, highlight): steaming pools with calcite and terracotta rims
and geyser cones in cold mountains and plateaus; size: the spread of the basin.

Table (`KindOptions`).

### `wonders.hot_springs.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.hot_springs.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.hot_springs.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `20`, range `1..=4096`.

### `wonders.hot_springs.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `wonders.world_tree`

The world tree (fantasy, legendary): one tree of 80 blocks and more; size: the
height.

Table (`KindOptions`).

### `wonders.world_tree.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.world_tree.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.world_tree.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `wonders.world_tree.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `wonders.floating_archipelago`

A floating archipelago (fantasy, legendary): 20 and more floating islands joined by
bridges of fallen logs; size: the spread.

Table (`KindOptions`).

### `wonders.floating_archipelago.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.floating_archipelago.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.floating_archipelago.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `300`, range `1..=4096`.

### `wonders.floating_archipelago.max_size`

Largest size, in blocks.

Type `i32`, default `600`, range `1..=4096`.

### `wonders.caldera_lake`

A caldera lake (fantasy, legendary): a vast volcano crater with a lake and an
island; size: the width of the caldera.

Table (`KindOptions`).

### `wonders.caldera_lake.enabled`

Whether the kind stands at all.

Type `bool`, default `false`.

### `wonders.caldera_lake.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.caldera_lake.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `400`, range `1..=4096`.

### `wonders.caldera_lake.max_size`

Largest size, in blocks.

Type `i32`, default `700`, range `1..=4096`.

### `wonders.great_canyon`

A great canyon (natural, legendary): a gorge across hot, dry land with bridges;
size: the length.

Table (`KindOptions`).

### `wonders.great_canyon.enabled`

Whether the kind stands at all.

Type `bool`, default `false`.

### `wonders.great_canyon.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `wonders.great_canyon.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `600`, range `1..=4096`.

### `wonders.great_canyon.max_size`

Largest size, in blocks.

Type `i32`, default `1200`, range `1..=4096`.

### `wonders.sinter_terraces`

Sinter terraces (fantasy, highlight): white calcite pools stepping down a slope from
a steaming spring in hills, mountains, savannas and badlands; size: the length of
the cascade.

Table (`KindOptions`).

### `wonders.sinter_terraces.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.sinter_terraces.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.25`, range `0.0..=10.0`.

### `wonders.sinter_terraces.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `wonders.sinter_terraces.max_size`

Largest size, in blocks.

Type `i32`, default `80`, range `1..=4096`.

### `wonders.volcano_vents`

Steaming vents on the flanks of volcanoes, per 100 blocks of a volcano's width: 0
none.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `wonders.dripstone_grottos`

Dripstone grottos (natural, highlight): a grotto dug into a slope of hills and
mountains, opening at its foot, with dripstone, stalactites and stalagmites; size: how
far it runs into the slope.

Table (`KindOptions`).

### `wonders.dripstone_grottos.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `wonders.dripstone_grottos.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.3`, range `0.0..=10.0`.

### `wonders.dripstone_grottos.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `12`, range `1..=4096`.

### `wonders.dripstone_grottos.max_size`

Largest size, in blocks.

Type `i32`, default `24`, range `1..=4096`.

### `wonders.overhangs`

Overhangs (natural, notable): rock shelves sticking out of the edges of high cliffs
in mountains, canyons, plateaus and coasts.

Table (`OverhangOptions`).

### `wonders.overhangs.enabled`

Whether shelves stick out of cliffs.

Type `bool`, default `true`.

### `wonders.overhangs.cell_blocks`

Blocks per cell side of their grid: at most one shelf per cell, where a cliff runs
through it.

Type `i32`, default `64`, range `32..=4096`.

### `wonders.overhangs.chance`

Share of the cells a cliff runs through that get a shelf.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `wonders.overhangs.min_drop_blocks`

Least drop below a cliff's edge for a shelf, in blocks.

Type `i32`, default `14`, range `12..=128`.

### `wonders.overhangs.min_reach_blocks`

Least reach of a shelf out over its cliff, in blocks.

Type `i32`, default `5`, range `3..=24`.

### `wonders.overhangs.max_reach_blocks`

Most reach of a shelf out over its cliff, in blocks.

Type `i32`, default `11`, range `3..=24`.

### `wonders.waterfall_caves`

Waterfall caves (natural, notable): a hollow behind the curtain of every river
waterfall of 12 blocks and more that falls free into its pool.

Type `bool`, default `true`.

## `[caves]`

Caves: the cave plan's provinces, caverns and their kinds. Kinds whose shapes are still
to come are off; switched on, they already show on the cave map.

### `caves.enabled`

Whether SoulGen plans caves at all; off, the underground is Vanilla's (the
`vanilla_caves` preset).

Type `bool`, default `true`.

### `caves.intensity`

How often cave highlights appear, as a factor on every kind's frequency: 0 none, 1
as tuned, 2 twice as often.

Type `f64`, default `1.0`, range `0.0..=2.0`.

### `caves.volume`

The cave air the provinces aim at, against Vanilla's: 1 as much.

Type `f64`, default `1.0`, range `0.5..=1.5`.

### `caves.spawn_clearance_blocks`

Blocks every cavern keeps from the spawn.

Type `i32`, default `200`, range `0..=4096`.

### `caves.structure_clearance_blocks`

Blocks every cavern keeps from the candidates of trial chambers, ancient cities and
strongholds.

Type `i32`, default `24`, range `0..=512`.

### `caves.hide_exposed_diamonds`

Whether diamond ore that caverns lay bare turns back into its stone, so exposed
diamonds stay as rare as the ore settings make them (at most half Vanilla's by
default). Ore inside the rock stays.

Type `bool`, default `true`.

### `caves.ground`

The closed ground over the caves.

Table (`GroundOptions`).

### `caves.ground.cover_blocks`

Blocks of rock below the ground that Vanilla's noise caves leave closed, on
average; 0 leaves the ground as open as Vanilla's.

Type `i32`, default `10`, range `0..=64`.

### `caves.ground.mouths`

Share of the land whose cover thins out, so caves open there as natural mouths.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `caves.ground.carved`

Share of Vanilla's carved caves that still start near the ground; the rest start
deep down instead.

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `caves.ground.ravine_relief`

How rugged the walls of ravines are: ledges, bulges and gullies up to a few blocks
deep; 0 leaves ravines to Vanilla, long and straight.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `caves.layers`

The depth layers.

Table (`LayerOptions`).

### `caves.layers.abyss_blocks`

Blocks of the abyss above the dimension's minimum (Overworld: Y −64 to −41).

Type `i32`, default `24`, range `1..=512`.

### `caves.layers.deep_blocks`

Blocks of the deep caves above the abyss (Overworld: Y −40 to −1).

Type `i32`, default `40`, range `1..=512`.

### `caves.layers.mouth_blocks`

Blocks of the mouths below the surface; the upper caves lie between them and the
deep caves.

Type `i32`, default `20`, range `1..=256`.

### `caves.provinces`

The provinces.

Table (`ProvincesOptions`).

### `caves.provinces.scale_blocks`

Blocks per cell of the province map: provinces are about 0.75 to 1.5 of it across.

Type `i32`, default `2048`, range `256..=16384`.

### `caves.provinces.blend_blocks`

Width of the band over which neighbouring provinces blend, in blocks.

Type `i32`, default `200`, range `1..=2048`.

### `caves.provinces.strength`

How far the provinces move the caves away from Vanilla's mix: 0 not at all, 1 fully.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `caves.provinces.randomness`

Share of provinces whose character ignores the surface above.

Type `f64`, default `0.3`, range `0.0..=1.0`.

### `caves.provinces.labyrinth`

Weight of labyrinths: winding passages, many junctions; under hills and forests.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.caverns`

Weight of cavern countries: big rooms; under mountains and plateaus.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.karst`

Weight of karst: stacked galleries, dripstone; under karst and humid inland.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.drowned`

Weight of drowned provinces: a water table; under swamps and low coasts.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.volcanic`

Weight of volcanic provinces: lava lakes, basalt; under hot mountains.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.frozen`

Weight of frozen provinces: ice caves; under snowy land.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.sandstone`

Weight of sandstone provinces: dry banded walls; under deserts and badlands.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.provinces.quiet`

Weight of quiet rock: few caves; about a sixth of the land.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.biomes`

The cave biomes below the provinces.

Table (`CaveBiomesOptions`).

### `caves.biomes.enabled`

Whether cave biomes follow the provinces; off, they lie where the surface's climate
puts them, as in Vanilla.

Type `bool`, default `true`.

### `caves.biomes.lush`

Lush caves: below drowned land, some labyrinths and cavern countries.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `caves.biomes.dripstone`

Dripstone caves: below karst, some cavern countries and labyrinths.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `caves.biomes.sulfur`

Sulfur caves: below volcanic land.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `caves.biomes.ice`

Ice caves: below frozen land.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `caves.materials`

Whether sandstone, volcanic and frozen provinces line their caves with their own
rock (sandstone or banded terracotta, basalt and tuff, packed ice); off, the caves
keep Vanilla's stone.

Type `bool`, default `true`.

### `caves.highlight`

Highlight caverns: great halls, chasms, crystal caverns; 2–4 per km².

Table (`TierOptions`).

### `caves.highlight.enabled`

Whether wonders of this tier stand at all.

Type `bool`, default `true`.

### `caves.highlight.cell_blocks`

Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
almost two cells apart.

Type `i32`, default `512`, range `64..=65536`.

### `caves.highlight.fill`

Share of cells holding a wonder in a region of average richness.

Type `f64`, default `0.8`, range `0.0..=1.0`.

### `caves.highlight.variation`

How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
stretches to regions with a wonder in every cell.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `caves.highlight.region_cells`

Size of the richer and quieter regions, in cells.

Type `f64`, default `6.0`, range `1.0..=64.0`.

### `caves.highlight.cluster`

Share of wonders that bring one or two more close by (a cluster of 2 or 3).

Type `f64`, default `0.15`, range `0.0..=1.0`.

### `caves.highlight.cluster_reach_blocks`

The farthest a wonder of a cluster stands from the first one, in blocks; below
`cell_blocks`.

Type `i32`, default `250`, range `16..=16384`.

### `caves.legendary`

Legendary caverns: the underground sea, the abyss, the hollow mountain, the crystal
heart and the frozen cathedral; about one per 36 km². The root cathedral lies under
the world trees instead.

Table (`TierOptions`).

### `caves.legendary.enabled`

Whether wonders of this tier stand at all.

Type `bool`, default `true`.

### `caves.legendary.cell_blocks`

Blocks per cell side of the tier's grid: the mean spacing of its wonders. Each cell
holds at most one, anywhere in it, so neighbours may stand from a few dozen blocks to
almost two cells apart.

Type `i32`, default `6144`, range `64..=65536`.

### `caves.legendary.fill`

Share of cells holding a wonder in a region of average richness.

Type `f64`, default `0.9`, range `0.0..=1.0`.

### `caves.legendary.variation`

How much richer and quieter regions differ: 0 the same everywhere, 1 from long empty
stretches to regions with a wonder in every cell.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `caves.legendary.region_cells`

Size of the richer and quieter regions, in cells.

Type `f64`, default `3.0`, range `1.0..=64.0`.

### `caves.legendary.cluster`

Share of wonders that bring one or two more close by (a cluster of 2 or 3).

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `caves.legendary.cluster_reach_blocks`

The farthest a wonder of a cluster stands from the first one, in blocks; below
`cell_blocks`.

Type `i32`, default `1024`, range `16..=16384`.

### `caves.great_halls`

Great halls (natural, highlight): ragged halls with columns, bridges and terraces;
size: the width.

Table (`KindOptions`).

### `caves.great_halls.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.great_halls.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `3.0`, range `0.0..=10.0`.

### `caves.great_halls.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `60`, range `1..=4096`.

### `caves.great_halls.max_size`

Largest size, in blocks.

Type `i32`, default `160`, range `1..=4096`.

### `caves.chasms`

Chasms (natural, highlight): ragged rifts crossed by natural bridges; size: the
length.

Table (`KindOptions`).

### `caves.chasms.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.chasms.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `caves.chasms.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `150`, range `1..=4096`.

### `caves.chasms.max_size`

Largest size, in blocks.

Type `i32`, default `500`, range `1..=4096`.

### `caves.mountain_halls`

Mountain halls (natural, highlight): halls inside high mountains with windows to
the outside; size: the width.

Table (`KindOptions`).

### `caves.mountain_halls.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.mountain_halls.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `caves.mountain_halls.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `50`, range `1..=4096`.

### `caves.mountain_halls.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `caves.underground_lakes`

Underground lakes (natural, highlight): still lakes on cavern floors; size: the
width.

Table (`KindOptions`).

### `caves.underground_lakes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.underground_lakes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.underground_lakes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `20`, range `1..=4096`.

### `caves.underground_lakes.max_size`

Largest size, in blocks.

Type `i32`, default `80`, range `1..=4096`.

### `caves.lava_lakes`

Lava lakes (natural, highlight): halls deep down whose floor holds a lava lake
with basalt and blackstone shores; size: the width of the hall.

Table (`KindOptions`).

### `caves.lava_lakes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.lava_lakes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.lava_lakes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `caves.lava_lakes.max_size`

Largest size, in blocks.

Type `i32`, default `100`, range `1..=4096`.

### `caves.glow_caverns`

Glow caverns (fantasy, highlight): halls with a starry ceiling of glow lichen,
curtains of glow berries and moss floors; their light keeps mobs away; size: the
width.

Table (`KindOptions`).

### `caves.glow_caverns.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.glow_caverns.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.glow_caverns.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `40`, range `1..=4096`.

### `caves.glow_caverns.max_size`

Largest size, in blocks.

Type `i32`, default `100`, range `1..=4096`.

### `caves.crystal_caverns`

Crystal caverns (fantasy, highlight): halls lined with amethyst, calcite and smooth
basalt, giant amethyst spires leaning out of floors and ceilings (no budding
amethyst); size: the width.

Table (`KindOptions`).

### `caves.crystal_caverns.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.crystal_caverns.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.crystal_caverns.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `caves.crystal_caverns.max_size`

Largest size, in blocks.

Type `i32`, default `80`, range `1..=4096`.

### `caves.mushroom_caverns`

Giant mushroom caverns (fantasy, highlight): halls of giant mushrooms; size: the
width.

Table (`KindOptions`).

### `caves.mushroom_caverns.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.mushroom_caverns.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.mushroom_caverns.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `50`, range `1..=4096`.

### `caves.mushroom_caverns.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `caves.dripstone_cathedrals`

Dripstone cathedrals (natural, highlight): dripstone caves with giant columns;
size: the width.

Table (`KindOptions`).

### `caves.dripstone_cathedrals.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.dripstone_cathedrals.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `caves.dripstone_cathedrals.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `40`, range `1..=4096`.

### `caves.dripstone_cathedrals.max_size`

Largest size, in blocks.

Type `i32`, default `100`, range `1..=4096`.

### `caves.shafts`

Shafts (natural, highlight): vertical pits linking cave levels, light shafts from the
surface; size: the depth.

Table (`KindOptions`).

### `caves.shafts.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.shafts.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.5`, range `0.0..=10.0`.

### `caves.shafts.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `20`, range `1..=4096`.

### `caves.shafts.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `caves.karst_galleries`

Karst galleries (natural, highlight): stacked levels of galleries in karst; size:
the width.

Table (`KindOptions`).

### `caves.karst_galleries.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.karst_galleries.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `caves.karst_galleries.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `200`, range `1..=4096`.

### `caves.karst_galleries.max_size`

Largest size, in blocks.

Type `i32`, default `440`, range `1..=4096`.

### `caves.walk_in_mouths`

Walk-in cave mouths (natural, highlight): big entrances in hillsides and cliffs;
size: the width of the mouth.

Table (`KindOptions`).

### `caves.walk_in_mouths.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.walk_in_mouths.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.6`, range `0.0..=10.0`.

### `caves.walk_in_mouths.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `8`, range `1..=4096`.

### `caves.walk_in_mouths.max_size`

Largest size, in blocks.

Type `i32`, default `30`, range `1..=4096`.

### `caves.sinkholes`

Sinkholes (natural, highlight): collapsed funnels into an upper cave; size: the
width.

Table (`KindOptions`).

### `caves.sinkholes.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.sinkholes.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.5`, range `0.0..=10.0`.

### `caves.sinkholes.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `caves.sinkholes.max_size`

Largest size, in blocks.

Type `i32`, default `70`, range `1..=4096`.

### `caves.sea_caves`

Sea caves (natural, highlight): caves in coastal cliffs at sea level; size: the
length.

Table (`KindOptions`).

### `caves.sea_caves.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.sea_caves.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.sea_caves.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `caves.sea_caves.max_size`

Largest size, in blocks.

Type `i32`, default `80`, range `1..=4096`.

### `caves.underground_sea`

The underground sea (natural, legendary): a vast cavern of columns over a lake with
an island, falls from its roof and, with fantasy on, a glowing ceiling; size: the
width.

Table (`KindOptions`).

### `caves.underground_sea.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.underground_sea.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.underground_sea.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `300`, range `1..=4096`.

### `caves.underground_sea.max_size`

Largest size, in blocks.

Type `i32`, default `600`, range `1..=4096`.

### `caves.abyss`

The abyss (natural, legendary): a ragged shaft from a sinkhole down to a lava lake
near the dimension's floor, a ledge spiralling down its walls, bridges across it and
side caves at every level; size: the width of the shaft.

Table (`KindOptions`).

### `caves.abyss.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.abyss.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.abyss.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `40`, range `1..=4096`.

### `caves.abyss.max_size`

Largest size, in blocks.

Type `i32`, default `100`, range `1..=4096`.

### `caves.hollow_mountain`

The hollow mountain (natural, legendary): a mountain hollowed into one cathedral with
windows in its flanks and terraces down its floor; size: the width.

Table (`KindOptions`).

### `caves.hollow_mountain.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.hollow_mountain.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `2.0`, range `0.0..=10.0`.

### `caves.hollow_mountain.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `120`, range `1..=4096`.

### `caves.hollow_mountain.max_size`

Largest size, in blocks.

Type `i32`, default `250`, range `1..=4096`.

### `caves.crystal_heart`

The crystal heart (fantasy, legendary): a giant geode cavern in shells of smooth
basalt, calcite and amethyst with giant crystals (no budding amethyst); size: the
width.

Table (`KindOptions`).

### `caves.crystal_heart.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.crystal_heart.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.crystal_heart.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `caves.crystal_heart.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `caves.root_cathedral`

The root cathedral (fantasy, legendary): a lush cavern right under every world tree,
hung with its roots, cave vines with glow berries and azaleas; size: the width.

Table (`KindOptions`).

### `caves.root_cathedral.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.root_cathedral.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.root_cathedral.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `60`, range `1..=4096`.

### `caves.root_cathedral.max_size`

Largest size, in blocks.

Type `i32`, default `120`, range `1..=4096`.

### `caves.frozen_cathedral`

The frozen cathedral (natural, legendary): an ice cavern of ice columns, frozen falls
and a blue ice floor in frozen provinces; size: the width.

Table (`KindOptions`).

### `caves.frozen_cathedral.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.frozen_cathedral.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.frozen_cathedral.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `80`, range `1..=4096`.

### `caves.frozen_cathedral.max_size`

Largest size, in blocks.

Type `i32`, default `160`, range `1..=4096`.

### `caves.magma_chambers`

Magma chambers (natural, highlight): closed halls deep in volcanic provinces, their
floor one lava lake, now and then a lava fall from the ceiling; size: the width.

Table (`KindOptions`).

### `caves.magma_chambers.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.magma_chambers.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `caves.magma_chambers.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `24`, range `1..=4096`.

### `caves.magma_chambers.max_size`

Largest size, in blocks.

Type `i32`, default `70`, range `1..=4096`.

### `caves.steam_grottos`

Steam grottos (fantasy, highlight): halls in volcanic provinces whose floor steps
down in calcite sinter with warm pools over magma; size: the width.

Table (`KindOptions`).

### `caves.steam_grottos.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.steam_grottos.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `0.6`, range `0.0..=10.0`.

### `caves.steam_grottos.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `30`, range `1..=4096`.

### `caves.steam_grottos.max_size`

Largest size, in blocks.

Type `i32`, default `60`, range `1..=4096`.

### `caves.underground_rivers`

Underground rivers (natural, highlight): galleries whose water steps down in small
falls, banks to walk on; in karst now and then from a ponor to a resurgence; size:
the length.

Table (`KindOptions`).

### `caves.underground_rivers.enabled`

Whether the kind stands at all.

Type `bool`, default `true`.

### `caves.underground_rivers.frequency`

How often it is drawn where it fits, relative to the other kinds of its tier: 2 twice
as often as 1. What stands changes less: no kind stands in two neighbouring cells,
and kinds that need rare ground (lakes, cenotes) stand only where they find it.

Type `f64`, default `1.5`, range `0.0..=10.0`.

### `caves.underground_rivers.min_size`

Smallest size, in blocks (what is measured depends on the kind).

Type `i32`, default `200`, range `1..=4096`.

### `caves.underground_rivers.max_size`

Largest size, in blocks.

Type `i32`, default `800`, range `1..=4096`.

### `caves.dressing`

Pocket dressing: the small sights of every cave.

Table (`DressingOptions`).

### `caves.dressing.enabled`

Whether caves get dressed at all.

Type `bool`, default `true`.

### `caves.dressing.density`

How richly, `0..=3`: 1 gives a small sight about every 30–60 blocks of passage,
0 leaves Vanilla's caves bare. Regions vary around it.

Type `f64`, default `1.0`, range `0.0..=3.0`.

### `caves.dressing.puddles`

Whether moss patches and rimstone get small pools of water, one block deep and
closed on all sides.

Type `bool`, default `true`.

### `caves.dressing.root_ceilings`

Whether the ceilings of caves near the surface under forests turn to rooted dirt
with hanging roots.

Type `bool`, default `true`.

### `caves.dressing.gardens`

Whether lush gardens (moss lawns, azaleas leaning to the light, dripleaf, cave
vines) grow under the light shafts of caverns.

Type `bool`, default `true`.

## `[surface]`

The surface: beaches along the coasts, bare rock on steep slopes and cliffs, beds and
banks of rivers and lakes. SoulGen paints them over the biomes' own surface, which
stays everywhere else.

### `surface.beaches`

Whether coasts get beaches: sand, gravel in cold climates, where the land meets the
sea low and gently.

Type `bool`, default `true`.

### `surface.beach_width_blocks`

How far beaches reach inland at most, in blocks; it varies along the coast.

Type `u32`, default `32`, range `4..=96`.

### `surface.beach_height_blocks`

How high above the sea beaches reach at most, in blocks: steeper coasts get
narrower beaches, and none where they would be thinner than 3 blocks.

Type `u32`, default `3`, range `1..=8`.

### `surface.dune_blocks`

Height of the tallest dunes behind the strand of sandy beaches, blocks; they vary
along the coast. 0 leaves beaches flat.

Type `u32`, default `4`, range `0..=8`.

### `surface.tide_pools`

About the share of the strand right at the sea's level that holds shallow tide
pools with ragged rims.

Type `f64`, default `0.15`, range `0.0..=0.6`.

### `surface.backshore`

Whether the beach biome's ground behind the beach frays from sand into grass and
coarse dirt, as the land takes over, instead of staying sand up to the neighbouring
biome's edge; hot dry coasts keep their sand.

Type `bool`, default `true`.

### `surface.close_flooded_rifts`

Whether the ground closes over ravines and caves that open at the sea's level in low
land by the coast: full of water, they look like rivers that never reach the sea.

Type `bool`, default `true`.

### `surface.rock_slope`

The slope from which the ground shows bare rock instead of soil, in blocks of rise
per block (1 is 45°, 1.7 is 60°); it varies a little, so rock fades in patches.

Type `f64`, default `1.2`, range `0.5..=4.0`.

### `surface.strata`

Whether bare rock shows natural layers (andesite, tuff, diorite, granite; calcite
and packed ice where cold, sandstone in deserts) rather than plain stone.

Type `bool`, default `true`.

### `surface.beds`

Whether the beds of rivers and lakes get gravel, sand, clay or mud.

Type `bool`, default `true`.

### `surface.banks`

Whether river banks get patches of sand, gravel or mud by the water.

Type `bool`, default `true`.

### `surface.river_rims`

Whether the green ground rivers bring into deserts frays at its edge: grass thins
out into coarse dirt and sand, with tufts of grass beyond, instead of a sharp line.

Type `bool`, default `true`.

### `surface.badlands_sand`

About the share of the badlands' ground that is red sand: their flats, washes and
shores, as below Vanilla's terracotta bands; slopes and cliffs show the bands. 0
leaves the bands everywhere.

Type `f64`, default `0.35`, range `0.0..=0.9`.

### `surface.patches`

Patches of variety inside every biome.

Table (`PatchesConfig`).

### `surface.patches.enabled`

Whether biomes get patches at all.

Type `bool`, default `true`.

### `surface.patches.meadows`

Flower meadows: dense flowers of a few kinds, changing from patch to patch, in
plains, meadows, forests and cherry groves.

Table (`PatchOptions`).

### `surface.patches.meadows.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.meadows.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.22`, range `0.0..=0.9`.

### `surface.patches.meadows.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `56`, range `8..=512`.

### `surface.patches.heath`

Heath: podzol, coarse and rooted dirt with ferns, bushes, azaleas and sweet berries
in taigas, plains and windswept hills.

Table (`PatchOptions`).

### `surface.patches.heath.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.heath.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.2`, range `0.0..=0.9`.

### `surface.patches.heath.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `72`, range `8..=512`.

### `surface.patches.moss`

Moss: moss blocks, carpets and mossy stones in old growth taigas, dark forests,
jungles and swamps; pale moss in the pale garden.

Table (`PatchOptions`).

### `surface.patches.moss.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.moss.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.3`, range `0.0..=0.9`.

### `surface.patches.moss.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `40`, range `8..=512`.

### `surface.patches.reeds`

Reed beds: sugar cane and firefly bushes on the shores of rivers and lakes, lily
pads and seagrass in their shallows, in every land biome Vanilla has sugar cane in.

Table (`PatchOptions`).

### `surface.patches.reeds.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.reeds.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.5`, range `0.0..=0.9`.

### `surface.patches.reeds.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `28`, range `8..=512`.

### `surface.patches.pools`

Pools: small shallow ponds on flat ground, on beds of clay or of sand over sandstone,
with reeds and firefly bushes at their rims, in grasslands, savannas, meadows,
forests, bamboo jungles and windswept hills, which have little other water.

Table (`PatchOptions`).

### `surface.patches.pools.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.pools.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.08`, range `0.0..=0.9`.

### `surface.patches.pools.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `40`, range `8..=512`.

### `surface.patches.alpine`

Alpine meadows: bands of flowers and grass on high ground of meadows, hills and
mountain forests.

Table (`PatchOptions`).

### `surface.patches.alpine.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.alpine.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.6`, range `0.0..=0.9`.

### `surface.patches.alpine.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `48`, range `8..=512`.

### `surface.patches.alpine_blocks`

How high above the sea alpine meadows begin, blocks (it varies by 12 either way).

Type `u32`, default `40`, range `16..=200`.

### `surface.patches.salt_flats`

Salt flats: white crusts of calcite with cracks and thin sheets of water on flat
ground of deserts and badlands.

Table (`PatchOptions`).

### `surface.patches.salt_flats.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.salt_flats.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.2`, range `0.0..=0.9`.

### `surface.patches.salt_flats.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `128`, range `8..=512`.

### `surface.patches.snow`

Snow: snow blocks under drifts of snow layers, and small frozen ponds, some on
clay, in snowy biomes and frozen peaks; on high ground of taigas and windswept
biomes too.

Table (`PatchOptions`).

### `surface.patches.snow.enabled`

Whether this kind of patch appears.

Type `bool`, default `true`.

### `surface.patches.snow.cover`

About the share of its biomes' ground the patches cover.

Type `f64`, default `0.3`, range `0.0..=0.9`.

### `surface.patches.snow.size_blocks`

About the width of one patch, blocks.

Type `u32`, default `40`, range `8..=512`.

### `surface.patches.snow_line_blocks`

How high above the sea snow patches begin in taigas and windswept biomes, blocks
(it varies by 12 either way); snowy biomes have them at any height.

Type `u32`, default `24`, range `0..=200`.

### `surface.materials`

Wonder surfaces: vivid strata, glacier tongues, basalt coasts, the wonders' rock.

Table (`MaterialsConfig`).

### `surface.materials.vivid_strata`

About the share of rugged land (mountains, canyons, mesas) whose cliffs show vivid
strata: bands of terracotta, granite, calcite, tuff and dripstone instead of the plain
layers of their climate. 0 none.

Type `f64`, default `0.4`, range `0.0..=1.0`.

### `surface.materials.glaciers`

About the share of the stream valleys of cold mountains that hold a glacier tongue:
packed ice over the stream with a core of blue ice and crevasses, down to where it
melts. 0 none.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `surface.materials.glacier_end_blocks`

The lowest a glacier tongue reaches in snowy land, in blocks above the sea: many end
up to 40 blocks higher, and in milder cold land 40 blocks higher still.

Type `i32`, default `25`, range `0..=320`.

### `surface.materials.basalt_coasts`

About the share of the coasts of cold and temperate land where hexagonal basalt
columns step into the sea (a fantasy element: times the fantasy intensity, none
without fantasy). 0 none.

Type `f64`, default `0.12`, range `0.0..=1.0`.

### `surface.materials.wonders`

Whether wonders wear their rock: volcanoes tuff slopes, basalt flows and a blackstone
crater, hot springs calcite sinter, the sea stacks of cool coasts basalt columns.

Type `bool`, default `true`.

## `[spawn]`

The spawn: where players of a new world first appear. SoulGen picks dry, fairly
flat, open land out of rivers near 0, 0; the server then puts the spawn on a block of
that area a player can stand on.

### `spawn.max_distance_blocks`

How far from 0, 0 the spawn may lie, in blocks. Without fitting land in reach the
server searches around 0, 0 itself.

Type `u32`, default `4096`, range `256..=32768`.

### `spawn.max_relief_blocks`

How many blocks the ground may rise or fall within 16 blocks of the spawn.

Type `u32`, default `6`, range `1..=64`.

### `spawn.temperate`

Whether the spawn prefers a temperate climate (plains, forests, taiga) to cold,
hot or very wet land, even somewhat farther from 0, 0.

Type `bool`, default `true`.

## `[nature]`

Nature: boulders, erratics, tors, spires, arches, scree, termite mounds, the forest
floor, beach life, rock gardens and dressed cliffs.

### `nature.enabled`

Whether SoulGen places natural features at all.

Type `bool`, default `true`.

### `nature.boulders`

Boulders: groups of half-sunk rocks; size: diameter of the largest one.

Table (`FeatureOptions`).

### `nature.boulders.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.boulders.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `2.5`, range `0.0..=11.0`.

### `nature.boulders.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `4`, range `1..=24`.

### `nature.boulders.max_size`

Largest size, in blocks.

Type `i32`, default `8`, range `1..=24`.

### `nature.erratics`

Erratics: lone big boulders on plains; size: diameter.

Table (`FeatureOptions`).

### `nature.erratics.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.erratics.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `0.6`, range `0.0..=11.0`.

### `nature.erratics.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `5`, range `1..=24`.

### `nature.erratics.max_size`

Largest size, in blocks.

Type `i32`, default `10`, range `1..=24`.

### `nature.tors`

Tors: stacked rock slabs on hills and plateaus; size: height.

Table (`FeatureOptions`).

### `nature.tors.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.tors.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `0.8`, range `0.0..=11.0`.

### `nature.tors.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `5`, range `1..=24`.

### `nature.tors.max_size`

Largest size, in blocks.

Type `i32`, default `10`, range `1..=24`.

### `nature.spires`

Spires: rock needles and hoodoos; size: height.

Table (`FeatureOptions`).

### `nature.spires.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.spires.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `0.7`, range `0.0..=11.0`.

### `nature.spires.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `9`, range `1..=24`.

### `nature.spires.max_size`

Largest size, in blocks.

Type `i32`, default `22`, range `1..=24`.

### `nature.arches`

Arches: natural rock arches; size: span between the feet.

Table (`FeatureOptions`).

### `nature.arches.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.arches.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `0.35`, range `0.0..=11.0`.

### `nature.arches.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `10`, range `1..=24`.

### `nature.arches.max_size`

Largest size, in blocks.

Type `i32`, default `18`, range `1..=24`.

### `nature.scree`

Scree: gravel and broken rock below cliffs; size: length of the fan.

Table (`FeatureOptions`).

### `nature.scree.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.scree.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `3.0`, range `0.0..=11.0`.

### `nature.scree.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `6`, range `1..=24`.

### `nature.scree.max_size`

Largest size, in blocks.

Type `i32`, default `11`, range `1..=24`.

### `nature.mounds`

Mounds: groups of termite mounds in savannas; size: height of the largest.

Table (`FeatureOptions`).

### `nature.mounds.enabled`

Whether the feature appears at all.

Type `bool`, default `true`.

### `nature.mounds.frequency`

Features per 100 chunks (16 × 16 blocks each) on the landform that suits it best;
fewer on others. All rock features together stand at most once per 9 chunks.

Type `f64`, default `0.8`, range `0.0..=11.0`.

### `nature.mounds.min_size`

Smallest size, in blocks (what is measured depends on the feature).

Type `i32`, default `3`, range `1..=24`.

### `nature.mounds.max_size`

Largest size, in blocks.

Type `i32`, default `7`, range `1..=24`.

### `nature.forest_floor`

The forest floor: stumps and mossy patches.

Table (`ForestFloorOptions`).

### `nature.forest_floor.enabled`

Whether forests get stumps and moss.

Type `bool`, default `true`.

### `nature.forest_floor.stumps`

Stumps per chunk in forests.

Type `f64`, default `0.25`, range `0.0..=4.0`.

### `nature.forest_floor.moss`

Mossy patches per chunk in old and wet forests (old growth taiga, dark forest,
jungle, pale garden).

Type `f64`, default `0.6`, range `0.0..=4.0`.

### `nature.beaches`

Beach life: driftwood, small rocks and tufts of plants.

Table (`BeachOptions`).

### `nature.beaches.enabled`

Whether beaches get driftwood, rocks and tufts.

Type `bool`, default `true`.

### `nature.beaches.driftwood`

Driftwood logs per chunk of beach or stony shore.

Type `f64`, default `0.2`, range `0.0..=4.0`.

### `nature.beaches.rocks`

Small rocks per chunk of beach or stony shore.

Type `f64`, default `0.3`, range `0.0..=4.0`.

### `nature.beaches.tufts`

Tufts of dry grass and dead bushes on the dunes, of short grass and ferns on the
back shore, per chunk of beach.

Type `f64`, default `3.0`, range `0.0..=4.0`.

### `nature.gardens`

Rock gardens: hoodoo valleys, stone forests, arch and tor groups, tree graveyards.

Table (`GardensOptions`).

### `nature.gardens.enabled`

Whether rock gardens appear at all.

Type `bool`, default `true`.

### `nature.gardens.spacing`

Side of the square cells, in blocks, each holding at most one garden.

Type `i32`, default `512`, range `256..=4096`.

### `nature.gardens.min_radius`

Smallest radius of a garden, in blocks.

Type `i32`, default `36`, range `16..=100`.

### `nature.gardens.max_radius`

Largest radius of a garden, in blocks.

Type `i32`, default `90`, range `16..=100`.

### `nature.gardens.chance`

Share of the cells holding a garden where the land suits one best, `0..=1`; it
changes slowly across the world, from none to twice this.

Type `f64`, default `0.4`, range `0.0..=1.0`.

### `nature.gardens.density`

Share of the chunks in the middle of a garden holding a member, `0..=1`; fewer
towards its edge.

Type `f64`, default `0.85`, range `0.05..=1.0`.

### `nature.gardens.hoodoo_valleys`

Weight of hoodoo valleys among the gardens (0: none).

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `nature.gardens.stone_forests`

Weight of stone forests.

Type `f64`, default `1.0`, range `0.0..=4.0`.

### `nature.gardens.arch_groups`

Weight of arch groups.

Type `f64`, default `0.8`, range `0.0..=4.0`.

### `nature.gardens.tor_groups`

Weight of tor groups.

Type `f64`, default `0.8`, range `0.0..=4.0`.

### `nature.gardens.tree_graveyards`

Weight of tree graveyards.

Type `f64`, default `0.8`, range `0.0..=4.0`.

### `nature.cliffs`

Hanging gardens and lush cave mouths on cliffs.

Table (`CliffsOptions`).

### `nature.cliffs.enabled`

Whether cliffs get dressed at all.

Type `bool`, default `true`.

### `nature.cliffs.hanging_gardens`

Share of the cliffs in humid biomes or above water that grow a hanging garden,
`0..=1`, in patches of a few hundred blocks.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `nature.cliffs.lush_cave_mouths`

Whether the faces and feet of cliffs over lush caves turn to moss, with azaleas,
dripleaves and glow berries.

Type `bool`, default `true`.

### `nature.cliffs.min_height`

The lowest face that gets dressed, in blocks.

Type `i32`, default `4`, range `2..=32`.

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

### `trees.variation`

How much the density of forests varies from place to place, in slow waves of about
120 blocks: 0 evenly, 0.35 from light woods to closed stands, 1 from bare to twice
as dense.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `trees.clearings`

Clearings and glades in forests.

Table (`ClearingsOptions`).

### `trees.clearings.enabled`

Whether forests get clearings.

Type `bool`, default `true`.

### `trees.clearings.spacing`

Side of the square cells, in blocks, each holding at most one clearing.

Type `i32`, default `128`, range `32..=2048`.

### `trees.clearings.min_radius`

Smallest radius of a clearing, in blocks (its edge waves by a third around it).

Type `i32`, default `7`, range `2..=200`.

### `trees.clearings.max_radius`

Largest radius of a clearing, in blocks.

Type `i32`, default `16`, range `2..=200`.

### `trees.clearings.biomes`

The biomes with clearings, with the share of cells holding one.

Type `Vec<PatchBiome>`, default `[{ biome = "minecraft:forest", chance = 0.4 }, { biome = "minecraft:flower_forest", chance = 0.3 }, { biome = "minecraft:birch_forest", chance = 0.4 }, { biome = "minecraft:old_growth_birch_forest", chance = 0.4 }, { biome = "minecraft:dark_forest", chance = 0.35 }, { biome = "minecraft:taiga", chance = 0.4 }, { biome = "minecraft:snowy_taiga", chance = 0.3 }, { biome = "minecraft:old_growth_pine_taiga", chance = 0.4 }, { biome = "minecraft:old_growth_spruce_taiga", chance = 0.4 }, { biome = "minecraft:windswept_forest", chance = 0.3 }, { biome = "minecraft:jungle", chance = 0.45 }, { biome = "minecraft:bamboo_jungle", chance = 0.3 }, { biome = "minecraft:cherry_grove", chance = 0.3 }, { biome = "minecraft:pale_garden", chance = 0.25 }, { biome = "minecraft:dappled_forest", chance = 0.35 }, { biome = "minecraft:wooded_badlands", chance = 0.3 }, { biome = "minecraft:swamp", chance = 0.2 }, { biome = "minecraft:savanna", chance = 0.5 }, { biome = "minecraft:savanna_plateau", chance = 0.5 }, { biome = "minecraft:windswept_savanna", chance = 0.4 }]`.

### `trees.clearings.biomes[].biome`

The biome, e.g. `minecraft:forest`.

Type `String`, default `""`.

### `trees.clearings.biomes[].chance`

Share of the patch cells that hold a patch where this biome is, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.clearings.lone_tree`

Chance that a clearing has a lone old tree in its middle: a giant where the species
grows giants (in savannas a giant acacia), `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.clearings.flowers`

Share of the grass in a clearing that gets a flower or fern, `0..=1`.

Type `f64`, default `0.1`, range `0.0..=1.0`.

### `trees.groves`

Groves of a second species in forests.

Table (`GrovesOptions`).

### `trees.groves.enabled`

Whether forests get groves of a second species.

Type `bool`, default `true`.

### `trees.groves.spacing`

Side of the square cells, in blocks, each holding at most one grove.

Type `i32`, default `192`, range `32..=2048`.

### `trees.groves.min_radius`

Smallest radius of a grove, in blocks.

Type `i32`, default `12`, range `2..=200`.

### `trees.groves.max_radius`

Largest radius of a grove, in blocks.

Type `i32`, default `28`, range `2..=200`.

### `trees.groves.share`

Share of the trees in a grove that are of its species, `0..=1`.

Type `f64`, default `0.85`, range `0.0..=1.0`.

### `trees.groves.kinds`

The kinds of groves.

Type `Vec<GroveKind>`, default `[{ biomes = ["minecraft:forest", "minecraft:flower_forest", "minecraft:windswept_forest", "minecraft:dark_forest"], chance = 0.3, species = "birch", trees_per_chunk = 6.0 }, { biomes = ["minecraft:taiga", "minecraft:old_growth_pine_taiga", "minecraft:old_growth_spruce_taiga"], chance = 0.3, species = "birch", trees_per_chunk = 6.0 }, { biomes = ["minecraft:birch_forest", "minecraft:old_growth_birch_forest"], chance = 0.25, species = "spruce", trees_per_chunk = 6.0 }, { biomes = ["minecraft:birch_forest", "minecraft:old_growth_birch_forest", "minecraft:taiga"], chance = 0.15, species = "oak", trees_per_chunk = 5.0 }, { biomes = ["minecraft:forest"], chance = 0.1, species = "dark_oak", trees_per_chunk = 8.0 }, { biomes = ["minecraft:meadow", "minecraft:windswept_hills"], chance = 0.3, species = "cherry", trees_per_chunk = 4.0 }, { biomes = ["minecraft:dark_forest"], chance = 0.2, species = "pale_oak", trees_per_chunk = 9.0 }]`.

### `trees.groves.kinds[].species`

The species of the grove, e.g. `birch`.

Type `String`, default `""`.

### `trees.groves.kinds[].biomes`

The biomes it grows in as groves.

Type `Vec<String>`, default `[]`.

### `trees.groves.kinds[].chance`

Share of the grove cells holding a grove of this kind where these biomes are, `0..=1`.
The kinds of a biome share its cells.

Type `f64`, default `0.2`, range `0.0..=1.0`.

### `trees.groves.kinds[].trees_per_chunk`

Trees per chunk in the grove, at least: a pocket of cherries stands dense even in
sparse hills.

Type `f64`, default `5.0`, range `0.0..=16.0`.

### `trees.autumn`

Autumn patches in forests.

Table (`AutumnOptions`).

### `trees.autumn.enabled`

Whether forests get autumn patches.

Type `bool`, default `true`.

### `trees.autumn.spacing`

Side of the square cells, in blocks, each holding at most one patch.

Type `i32`, default `256`, range `32..=2048`.

### `trees.autumn.min_radius`

Smallest radius of a patch, in blocks.

Type `i32`, default `16`, range `2..=200`.

### `trees.autumn.max_radius`

Largest radius of a patch, in blocks.

Type `i32`, default `36`, range `2..=200`.

### `trees.autumn.biomes`

The biomes with autumn patches, with the share of cells holding one.

Type `Vec<PatchBiome>`, default `[{ biome = "minecraft:forest", chance = 0.35 }, { biome = "minecraft:flower_forest", chance = 0.3 }, { biome = "minecraft:birch_forest", chance = 0.35 }, { biome = "minecraft:old_growth_birch_forest", chance = 0.35 }, { biome = "minecraft:dark_forest", chance = 0.2 }, { biome = "minecraft:windswept_forest", chance = 0.25 }]`.

### `trees.autumn.biomes[].biome`

The biome, e.g. `minecraft:forest`.

Type `String`, default `""`.

### `trees.autumn.biomes[].chance`

Share of the patch cells that hold a patch where this biome is, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.autumn.species`

The species whose leaves turn.

Type `Vec<String>`, default `["oak", "birch", "dark_oak"]`.

### `trees.autumn.share`

Share of those trees in a patch that turn, `0..=1`.

Type `f64`, default `0.85`, range `0.0..=1.0`.

### `trees.autumn.litter`

Share of the ground in a patch covered with leaf litter, `0..=1`.

Type `f64`, default `0.25`, range `0.0..=1.0`.

### `trees.autumn.pumpkins`

Share of the ground in a patch with a pumpkin, `0..=1`.

Type `f64`, default `0.004`, range `0.0..=0.1`.

### `trees.thickets`

Bamboo thickets in jungles.

Table (`ThicketsOptions`).

### `trees.thickets.enabled`

Whether SoulGen grows the bamboo of jungles in thickets.

Type `bool`, default `true`.

### `trees.thickets.biomes`

The biomes with thickets, with the share of their ground the thickets cover.

Type `Vec<PatchBiome>`, default `[{ biome = "minecraft:bamboo_jungle", chance = 0.55 }, { biome = "minecraft:jungle", chance = 0.07 }]`.

### `trees.thickets.biomes[].biome`

The biome, e.g. `minecraft:forest`.

Type `String`, default `""`.

### `trees.thickets.biomes[].chance`

Share of the patch cells that hold a patch where this biome is, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.thickets.density`

Share of the ground in a thicket with a bamboo stalk, `0..=1`.

Type `f64`, default `0.4`, range `0.0..=1.0`.

### `trees.thickets.podzol`

Share of the stalks with podzol at their foot, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.fireflies`

Firefly groves in swamps.

Table (`FirefliesOptions`).

### `trees.fireflies.enabled`

Whether swamps get firefly groves.

Type `bool`, default `true`.

### `trees.fireflies.spacing`

Side of the square cells, in blocks, each holding at most one grove.

Type `i32`, default `160`, range `32..=2048`.

### `trees.fireflies.min_radius`

Smallest radius of a grove, in blocks.

Type `i32`, default `12`, range `2..=200`.

### `trees.fireflies.max_radius`

Largest radius of a grove, in blocks.

Type `i32`, default `28`, range `2..=200`.

### `trees.fireflies.biomes`

The biomes with firefly groves, with the share of cells holding one.

Type `Vec<PatchBiome>`, default `[{ biome = "minecraft:swamp", chance = 0.5 }, { biome = "minecraft:mangrove_swamp", chance = 0.4 }]`.

### `trees.fireflies.biomes[].biome`

The biome, e.g. `minecraft:forest`.

Type `String`, default `""`.

### `trees.fireflies.biomes[].chance`

Share of the patch cells that hold a patch where this biome is, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.fireflies.bushes`

Share of the ground in a grove with a firefly bush, `0..=1`; twice as many by water.

Type `f64`, default `0.1`, range `0.0..=1.0`.

### `trees.fireflies.lily_pads`

Share of the shallow water in a grove with a lily pad, `0..=1`.

Type `f64`, default `0.3`, range `0.0..=1.0`.

### `trees.fireflies.species`

The species of the grove's trees (empty: the biome's own).

Type `String`, default `"mangrove"`.

### `trees.fireflies.trees_per_chunk`

Trees per chunk in the grove, at least.

Type `f64`, default `4.0`, range `0.0..=16.0`.

### `trees.paths`

Paths through jungles and the undergrowth they wind through.

Table (`PathsOptions`).

### `trees.paths.enabled`

Whether jungles get paths and undergrowth.

Type `bool`, default `true`.

### `trees.paths.biomes`

The biomes with paths and undergrowth.

Type `Vec<String>`, default `["minecraft:jungle", "minecraft:bamboo_jungle", "minecraft:sparse_jungle"]`.

### `trees.paths.spacing`

Mean distance between the junctions of the network, in blocks.

Type `i32`, default `44`, range `32..=512`.

### `trees.paths.links`

Share of neighbouring junctions joined by a path, `0..=1`; it varies in slow waves.
Below about 0.5 the network falls apart into separate trails.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `trees.paths.width`

Mean width of the tread, in blocks.

Type `f64`, default `2.4`, range `1.0..=6.0`.

### `trees.paths.meander`

How far paths swing out from a straight line, as a share of their length.

Type `f64`, default `0.22`, range `0.0..=0.4`.

### `trees.paths.clearance`

How far trunks keep from the edge of a path, in blocks; giants on buttress roots
keep 4 more.

Type `i32`, default `1`, range `0..=8`.

### `trees.paths.clearings`

Whether junctions lie in the jungle's clearings where a cell holds one, so that paths
lead through the glades.

Type `bool`, default `true`.

### `trees.paths.tread`

The blocks of the tread, mixed in patches.

Type `Vec<TreadBlock>`, default `[{ block = "minecraft:coarse_dirt", share = 0.35 }, { block = "minecraft:podzol[snowy=false]", share = 0.25 }, { block = "minecraft:rooted_dirt", share = 0.15 }, { block = "minecraft:moss_block", share = 0.15 }, { block = "minecraft:gravel", share = 0.1 }]`.

### `trees.paths.tread[].block`

The block state, e.g. `minecraft:coarse_dirt`.

Type `String`, default `""`.

### `trees.paths.tread[].share`

Its share of the tread, relative to the other blocks'.

Type `f64`, default `1.0`, range `0.0..=1.0`.

### `trees.paths.border`

Share of the border of a path with a fern or bush, `0..=1`.

Type `f64`, default `0.3`, range `0.0..=1.0`.

### `trees.paths.undergrowth`

Share of the open forest floor of the biomes with a fern or bush, `0..=1`.

Type `f64`, default `0.12`, range `0.0..=1.0`.

### `trees.oak`

Oaks: round crowns on spreading branches, broad old giants; fallen trunks.

Table (`SpeciesOptions`).

### `trees.oak.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.oak.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:plains", trees_per_chunk = 0.15 }, { biome = "minecraft:sunflower_plains", trees_per_chunk = 0.15 }, { biome = "minecraft:meadow", trees_per_chunk = 0.12 }, { biome = "minecraft:forest", trees_per_chunk = 5.0 }, { biome = "minecraft:flower_forest", trees_per_chunk = 3.0 }, { biome = "minecraft:dark_forest", trees_per_chunk = 1.5 }, { biome = "minecraft:windswept_hills", trees_per_chunk = 0.4 }, { biome = "minecraft:windswept_forest", trees_per_chunk = 2.5 }, { biome = "minecraft:savanna", trees_per_chunk = 0.25 }, { biome = "minecraft:wooded_badlands", trees_per_chunk = 4.0 }, { biome = "minecraft:swamp", trees_per_chunk = 2.5 }, { biome = "minecraft:jungle", trees_per_chunk = 1.0 }, { biome = "minecraft:sparse_jungle", trees_per_chunk = 0.5 }, { biome = "minecraft:bamboo_jungle", trees_per_chunk = 0.4 }, { biome = "minecraft:river", trees_per_chunk = 0.06 }, { biome = "minecraft:frozen_river", trees_per_chunk = 0.04 }, { biome = "minecraft:ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:deep_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:warm_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:lukewarm_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:deep_lukewarm_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:cold_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:deep_cold_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:frozen_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:deep_frozen_ocean", trees_per_chunk = 0.08 }, { biome = "minecraft:dripstone_caves", trees_per_chunk = 0.15 }, { biome = "minecraft:deep_dark", trees_per_chunk = 0.15 }]`.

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

Type `i32`, default `14`, range `2..=48`.

### `trees.oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

### `trees.oak.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.03`, range `0.0..=1.0`.

### `trees.birch`

Birches: slender white trunks with narrow, airy crowns.

Table (`SpeciesOptions`).

### `trees.birch.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.birch.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:forest", trees_per_chunk = 2.5 }, { biome = "minecraft:flower_forest", trees_per_chunk = 2.0 }, { biome = "minecraft:birch_forest", trees_per_chunk = 7.0 }, { biome = "minecraft:old_growth_birch_forest", trees_per_chunk = 9.0 }, { biome = "minecraft:meadow", trees_per_chunk = 0.12 }, { biome = "minecraft:dark_forest", trees_per_chunk = 1.0 }]`.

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

Type `i32`, default `7`, range `2..=48`.

### `trees.birch.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `15`, range `2..=48`.

### `trees.birch.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.birch.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.03`, range `0.0..=1.0`.

### `trees.spruce`

Spruces and pines: conical crowns in tiers, bare-trunked pines, 2×2 giants.

Table (`SpeciesOptions`).

### `trees.spruce.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.spruce.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:taiga", trees_per_chunk = 7.0 }, { biome = "minecraft:snowy_taiga", trees_per_chunk = 6.0 }, { biome = "minecraft:old_growth_pine_taiga", trees_per_chunk = 9.0 }, { biome = "minecraft:old_growth_spruce_taiga", trees_per_chunk = 9.0 }, { biome = "minecraft:grove", trees_per_chunk = 5.0 }, { biome = "minecraft:snowy_plains", trees_per_chunk = 0.12 }, { biome = "minecraft:ice_spikes", trees_per_chunk = 0.08 }, { biome = "minecraft:windswept_hills", trees_per_chunk = 0.5 }, { biome = "minecraft:windswept_gravelly_hills", trees_per_chunk = 0.5 }, { biome = "minecraft:windswept_forest", trees_per_chunk = 4.0 }, { biome = "minecraft:dappled_forest", trees_per_chunk = 0.8 }]`.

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

Type `i32`, default `7`, range `2..=48`.

### `trees.spruce.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `18`, range `2..=48`.

### `trees.spruce.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.7`, range `0.0..=1.0`.

### `trees.spruce.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.03`, range `0.0..=1.0`.

### `trees.jungle`

Jungle trees: emergent 2×2 giants with buttresses and long vines, crowns with cocoa,
bushes in the understory.

Table (`SpeciesOptions`).

### `trees.jungle.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.jungle.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:jungle", trees_per_chunk = 12.0 }, { biome = "minecraft:sparse_jungle", trees_per_chunk = 2.5 }, { biome = "minecraft:bamboo_jungle", trees_per_chunk = 4.0 }]`.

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

Type `i32`, default `8`, range `2..=48`.

### `trees.jungle.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `16`, range `2..=48`.

### `trees.jungle.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.9`, range `0.0..=1.0`.

### `trees.jungle.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.02`, range `0.0..=1.0`.

### `trees.acacia`

Acacias: leaning, forking trunks with flat umbrella crowns.

Table (`SpeciesOptions`).

### `trees.acacia.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.acacia.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:savanna", trees_per_chunk = 1.2 }, { biome = "minecraft:savanna_plateau", trees_per_chunk = 1.5 }, { biome = "minecraft:windswept_savanna", trees_per_chunk = 1.5 }]`.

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

Type `i32`, default `6`, range `2..=48`.

### `trees.acacia.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `10`, range `2..=48`.

### `trees.acacia.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:dark_forest", trees_per_chunk = 10.0 }]`.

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

Type `i32`, default `6`, range `2..=48`.

### `trees.dark_oak.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `11`, range `2..=48`.

### `trees.dark_oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:mangrove_swamp", trees_per_chunk = 9.0 }]`.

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

Type `i32`, default `6`, range `2..=48`.

### `trees.mangrove.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `11`, range `2..=48`.

### `trees.mangrove.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:cherry_grove", trees_per_chunk = 5.0 }]`.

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

Type `i32`, default `7`, range `2..=48`.

### `trees.cherry.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `11`, range `2..=48`.

### `trees.cherry.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:pale_garden", trees_per_chunk = 9.0 }]`.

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

Type `i32`, default `7`, range `2..=48`.

### `trees.pale_oak.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `13`, range `2..=48`.

### `trees.pale_oak.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.6`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:lush_caves", trees_per_chunk = 1.2 }]`.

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

Type `i32`, default `4`, range `2..=48`.

### `trees.azalea.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `7`, range `2..=48`.

### `trees.azalea.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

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

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:dappled_forest", trees_per_chunk = 7.0 }]`.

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

Type `i32`, default `11`, range `2..=48`.

### `trees.poplar.max_height`

Height of the oldest ordinary trees, in blocks; giants grow beyond it.

Type `i32`, default `19`, range `2..=48`.

### `trees.poplar.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.5`, range `0.0..=1.0`.

### `trees.poplar.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.12`, range `0.0..=1.0`.

### `trees.huge_mushroom`

Huge mushrooms: red domes and brown flat caps in dark forests.

Table (`SpeciesOptions`).

### `trees.huge_mushroom.enabled`

Whether the species grows at all.

Type `bool`, default `true`.

### `trees.huge_mushroom.biomes`

The biomes it grows in, with their densities.

Type `Vec<BiomeDensity>`, default `[{ biome = "minecraft:dark_forest", trees_per_chunk = 0.6 }]`.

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

Type `i32`, default `8`, range `2..=48`.

### `trees.huge_mushroom.giant`

Chance that a giant site ([`TreesConfig::giants`]) in its biomes holds a giant of
this species instead of an ordinary old tree, `0..=1`.

Type `f64`, default `0.4`, range `0.0..=1.0`.

### `trees.huge_mushroom.fallen`

Share of its trees lying fallen on the ground, `0..=1`.

Type `f64`, default `0.0`, range `0.0..=1.0`.

## `[ores]`

Ores of the Overworld: how often the features step places each ore's Vanilla ore features, as a factor of
Vanilla's world average (1 is Vanilla, 0.5 half as many, 0 none), and the ore provinces:
regions whose geology makes them richer in some ores (`docs/design/ore-provinces.md`).
Ore veins in the terrain (large iron and copper veins) and loot are not changed.
Switching an ore off makes it unobtainable from ore blocks; the defaults never do.

### `ores.provinces`

Whether ore provinces vary the ores by region; without them every ore is spread
evenly at its scale, as in Vanilla.

Type `bool`, default `true`.

### `ores.coal`

Coal ore.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.copper`

Copper ore, including the large copper ore of dripstone caves.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.iron`

Iron ore.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.gold`

Gold ore, including the extra gold of badlands.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.redstone`

Redstone ore.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.lapis`

Lapis lazuli ore.

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.diamond`

Diamond ore: half of Vanilla's by default, so wealth does not come easy.

Type `f64`, default `0.5`, range `0.0..=10.0`.

### `ores.emerald`

Emerald ore (only in mountain biomes, as in Vanilla).

Type `f64`, default `1.0`, range `0.0..=10.0`.

### `ores.exposed`

Exposed ores: how much of each ore lying open to caves turns back into rock.

Table (`ExposedOptions`).

### `ores.exposed.coal`

Coal ore.

Type `f64`, default `0.35`, range `0.0..=1.0`.

### `ores.exposed.copper`

Copper ore.

Type `f64`, default `0.3`, range `0.0..=1.0`.

### `ores.exposed.iron`

Iron ore.

Type `f64`, default `0.1`, range `0.0..=1.0`.

### `ores.exposed.gold`

Gold ore.

Type `f64`, default `0.15`, range `0.0..=1.0`.

### `ores.exposed.redstone`

Redstone ore.

Type `f64`, default `0.05`, range `0.0..=1.0`.

### `ores.exposed.lapis`

Lapis lazuli ore.

Type `f64`, default `0.05`, range `0.0..=1.0`.

### `ores.exposed.diamond`

Diamond ore (the caverns also hide every diamond they lay bare,
`caves.hide_exposed_diamonds`).

Type `f64`, default `0.0`, range `0.0..=1.0`.

### `ores.exposed.emerald`

Emerald ore.

Type `f64`, default `0.1`, range `0.0..=1.0`.

### `ores.mountain_belt`

Mountain belts: young ranges where erosion is low.

Table (`MountainBeltOptions`).

### `ores.mountain_belt.coal`

Coal.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.mountain_belt.copper`

Copper.

Type `f64`, default `2.0`, range `0.1..=10.0`.

### `ores.mountain_belt.iron`

Iron.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.mountain_belt.gold`

Gold.

Type `f64`, default `2.0`, range `0.1..=10.0`.

### `ores.mountain_belt.redstone`

Redstone.

Type `f64`, default `1.5`, range `0.1..=10.0`.

### `ores.mountain_belt.lapis`

Lapis lazuli.

Type `f64`, default `2.5`, range `0.1..=10.0`.

### `ores.mountain_belt.diamond`

Diamond.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.mountain_belt.emerald`

Emerald: richest in the cores of the ranges.

Type `f64`, default `2.5`, range `0.1..=10.0`.

### `ores.arid`

Arid lands: hot deserts and badlands.

Table (`AridOptions`).

### `ores.arid.coal`

Coal.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.arid.copper`

Copper.

Type `f64`, default `2.5`, range `0.1..=10.0`.

### `ores.arid.iron`

Iron.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.arid.gold`

Gold.

Type `f64`, default `2.0`, range `0.1..=10.0`.

### `ores.arid.redstone`

Redstone.

Type `f64`, default `2.0`, range `0.1..=10.0`.

### `ores.arid.lapis`

Lapis lazuli.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.arid.diamond`

Diamond.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.arid.emerald`

Emerald.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield`

Shields: old, worn-flat ground far inland.

Table (`ShieldOptions`).

### `ores.shield.coal`

Coal.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield.copper`

Copper.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield.iron`

Iron.

Type `f64`, default `3.0`, range `0.1..=10.0`.

### `ores.shield.gold`

Gold.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield.redstone`

Redstone.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield.lapis`

Lapis lazuli.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.shield.diamond`

Diamond.

Type `f64`, default `2.5`, range `0.1..=10.0`.

### `ores.shield.emerald`

Emerald.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin`

Lowland basins: flat, not dry lowland towards the coasts.

Table (`BasinOptions`).

### `ores.basin.coal`

Coal.

Type `f64`, default `3.0`, range `0.1..=10.0`.

### `ores.basin.copper`

Copper.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin.iron`

Iron.

Type `f64`, default `1.3`, range `0.1..=10.0`.

### `ores.basin.gold`

Gold.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin.redstone`

Redstone.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin.lapis`

Lapis lazuli.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin.diamond`

Diamond.

Type `f64`, default `1.0`, range `0.1..=10.0`.

### `ores.basin.emerald`

Emerald.

Type `f64`, default `1.0`, range `0.1..=10.0`.

## `[feature_boosts]`

Feature boosts: Vanilla's decorative features placed more often where the landscape
suits them, each only in the biomes that have it. A boost is the factor in the heart of
its region (1: as in Vanilla); outside the regions nothing changes, except geodes,
which are balanced so the land has as many as in Vanilla.

### `feature_boosts.enabled`

Whether the boosts apply.

Type `bool`, default `true`.

### `feature_boosts.coral`

Coral reefs and sea pickles in warm seas near the coast (lagoons).

Type `f64`, default `3.0`, range `1.0..=16.0`.

### `feature_boosts.geodes`

Amethyst geodes in the mountain belts (volcanic rock); balanced, so there are fewer
elsewhere and the land keeps Vanilla's number of geodes and budding amethyst.

Type `f64`, default `2.5`, range `1.0..=10.0`.

### `feature_boosts.glow_lichen`

Glow lichen in the caves under humid land and in drowned and cavern provinces.

Type `f64`, default `2.5`, range `1.0..=16.0`.

### `feature_boosts.dripstone`

Dripstone (clusters, large and pointed dripstone) in the dripstone caves under humid
land far inland and in karst cave provinces.

Type `f64`, default `2.0`, range `1.0..=16.0`.

### `feature_boosts.lush`

Lush caves' vegetation (moss, azaleas, dripleaf, cave vines, spore blossoms, clay
pools) in the lush caves of drowned and karst cave provinces.

Type `f64`, default `2.0`, range `1.0..=16.0`.

### `feature_boosts.flowers`

Flowers, wildflowers and sunflowers in flower valleys.

Type `f64`, default `4.0`, range `1.0..=16.0`.

### `feature_boosts.flower_valley_spacing_blocks`

Average distance between flower valleys, in blocks.

Type `f64`, default `320.0`, range `64.0..=4096.0`.

### `feature_boosts.flower_valley_density`

Share of the possible flower valleys that bloom: below 1 leaves random gaps.

Type `f64`, default `0.7`, range `0.0..=1.0`.

### `feature_boosts.flower_valley_radius_blocks`

Radius of the largest flower valleys, in blocks; each is between half and all of
it. At most half the spacing.

Type `f64`, default `96.0`, range `16.0..=1024.0`.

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
