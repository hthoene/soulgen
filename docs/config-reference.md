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
