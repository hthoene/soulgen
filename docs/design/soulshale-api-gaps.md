# Soulshale generator API: what SoulGen needs and what is missing

Status: analysis, no Soulshale change made yet. Based on `soulshale` `dev` at `99c8e5228`
(interface `soulshale.slots` 1.6).

Sources read: `crates/soulshale-abi/src/slots.rs` (ABI), `crates/soulshale-plugin/src/slots.rs`
(Rust SDK), `crates/soulshale-chunk/src/slots.rs` (host slot traits),
`crates/soulshale-plugin-bridge/src/chunk_generator.rs` (adapter that runs a plugin generator),
`crates/soulshale-worldgen` (built-in Vanilla pipeline), `docs/plugins-providers.md`,
`docs/worlds.md`, `docs/plugins.md`, `examples/generator`.

## How a plugin generator works today

```mermaid
flowchart LR
    S[StructureStarts<br/>built-in only] --> B[Biomes<br/>built-in, then plugin BIOMES]
    B --> T[Terrain<br/>NOISE, SURFACE+BEDROCK, CAVES<br/>built-in part, then plugin part]
    T --> F[Features<br/>built-in DECORATIONS+STRUCTURES,<br/>then plugin POPULATE on 3x3]
    F --> L[Light<br/>host] --> M[Spawn<br/>built-in MOBS]
```

- A plugin registers one `GeneratorSpec` (`slots::generator`); per world it returns a
  `GenStepMask`: which built-in parts run and which plugin parts `run_step` is called for. In
  every step the built-in part runs first, then the plugin's.
- The plugin gets whole chunks as dense `u32` block state arrays (`GenChunk`, 16×16×height) and
  4×4×4 biome cells; `POPULATE` gets the 3×3 area around a chunk (`radius = 1`), four areas per
  call. Records are valid only during the call. Calls come from many world generation threads at
  once (`Send + Sync` instance, `&self`).
- Optional `biomes(positions)` answers single biome cells for the built-in structures,
  carvers and `/locate` (Bukkit's custom biome source). Optional `populate` /
  `populate_with_data` add entities and block entities (SNBT through a sink).
- The built-in generator reads its worldgen registries (noise settings, biomes, placed
  features, structures) from the world's loaded data packs; a plugin package with
  `pack.mcmeta` is loaded as data pack `plugin/<id>`.

## Needs, ordered by importance

Legend: **OK** works today, **partial** works with workarounds or loss, **missing** not possible.

### 1. Own terrain shape while keeping Vanilla structures, caves, aquifers and ore veins — missing

What SoulGen needs: its own height/shape (big mountains, deep river valleys, oceans) with
Vanilla's noise caves, aquifers (water and lava under our terrain), ore veins (the only source
of `raw_copper_block` / `raw_iron_block`, required by the block-coverage rule) and every
structure sitting correctly on our terrain.

Current support:
- `gen_step::NOISE` is all-or-nothing. Noise caves (cheese, spaghetti, noodle), aquifers and ore
  veins are part of Vanilla's final density in the noise step, not of `CAVES` (which is only the
  carvers: caves and canyons). A plugin that does its own `NOISE` loses all three.
- Built-in structures place themselves with `TerrainGenerator::base_height` / `base_column`
  (`soulshale-worldgen/src/generator.rs`), which sample **Vanilla's** noise column, not the
  plugin's terrain: villages, pillager outposts, shipwrecks, ruined portals, trail ruins, buried
  treasure etc. float or are buried on SoulGen terrain. There is no equivalent of Bukkit's
  `ChunkGenerator.getBaseHeight`.
- The beardifier (terrain adapted around villages, ancient cities, trail ruins) is part of the
  built-in density; with plugin noise there is none and the plugin never sees the structure
  pieces in its terrain step.
- Built-in `SURFACE` on plugin terrain uses Vanilla's preliminary surface level
  (`above_preliminary_surface` gates the whole overworld surface rule; `material/condition.rs`),
  computed from Vanilla's noise: where SoulGen terrain is below Vanilla's, there is no grass;
  the aquifer the carvers use also follows Vanilla's terrain.
- Built-in carvers run only inside the built-in surface part (`build_terrain`: the carving mask
  is made only when `steps.surface`), so `CAVES` without built-in `SURFACE` carves nothing.

Gap: no way to give the built-in parts the plugin's terrain shape.

Proposed Soulshale change (recommended, **A: plugin density functions**):
- `soulshale.slots` 1.7 appends `fn density_function(plugin, spec: In<DensityFunctionSpec>)`:
  a plugin registers a named density function type `<plugin>:<name>` that data pack
  `noise_settings` may reference like any built-in type. `DensityFunctionSpec` (size-prefixed)
  holds `user`, a batch sampler
  `fn(user, positions: Items<BlockPos>, out: ItemsMut<f64>) -> Status` (called from many
  threads, pure function of position and seed) and the value bounds `min`, `max` (the density
  bounds analysis, `density/bounds.rs`, needs them to skip sampling above the terrain).
- The host's density compiler gets a node that calls the sampler on whole batches (the cell
  corners of a `sample_volume`, the columns of `base_height`), never per block.
- `GeneratorSpec` 1.7 appends `noise_settings: Str`: the key of the noise settings the built-in
  parts of this instance use (e.g. `soulgen:overworld`, shipped in SoulGen's plugin data
  pack), instead of the dimension's.
- SoulGen then ships a noise router that is Vanilla's with the terrain inputs (`depth`,
  `sloped_cheese`, `preliminary_surface_level`, `initial_density_without_jaggedness`) replaced
  by `soulgen:*` functions. Noise caves, aquifers, ore veins, beardifier, surface rules,
  carvers, `base_height` for structures and the spawn search all follow SoulGen's terrain with
  no further API. SoulGen still adds rivers' water, waterfalls and its own surface in its
  `NOISE` / `SURFACE` hooks after the built-in parts.
- ABI: additive only (new function at the end of the table, new field at the end of a
  size-prefixed record); older hosts answer null for 1.7 and SoulGen refuses to load with a clear
  message.

Alternative (**B: minimal hooks**, if A is rejected): SoulGen does `NOISE` itself and
re-implements caves, aquifers and ore veins; Soulshale adds
- `GeneratorSpec.heights: Option<fn(user, columns: Items<ColumnPos>, heightmap: u32, out: ItemsMut<i32>)>`
  (Bukkit's `getBaseHeight`) used by `base_height`/`base_column` when present;
- the preliminary surface taken from the chunk's own blocks (heightmap after the plugin's
  noise) when the built-in noise part does not run (host-internal, no ABI);
- carvers independent of the built-in surface part (host-internal);
- the structure pieces that reach a chunk (box, `terrain_adaptation`) as a read-only list in the
  terrain call, so the plugin can build its own beard (`GeneratorTerrainFn` with
  `Items<GenStructurePiece>`, new optional field of `GeneratorSpec`).

B costs SoulGen much more code (Vanilla's caves and aquifers are large and must look the
same) and keeps two terrain models in sync; A reuses Soulshale's optimised exact engine.
Decision belongs to the architecture (#3); performance of A must be measured (FFI per batch of
cell corners, ~1.2k samples per chunk for an interpolated function).

### 2. Built-in structures in SoulGen's biomes — partial (SDK gap)

Current support: the ABI has `GeneratorSpec.biomes` (cell biomes for structure checks,
carvers, `/locate biome`, stronghold rings). The safe Rust SDK (`soulshale-plugin`
`slots::generator`) always passes `biomes: None`, `populate: None`, `populate_with_data: None`;
its `ChunkGenerator` trait has only `steps` and `step`. Without `biomes`, structures ask
Vanilla's biome source: villages, monuments, mansions etc. would start where Vanilla's biomes
are, not SoulGen's.

Gap: the SDK does not expose `biomes`, `populate` (entities) and `populate_with_data`.

Proposed change (SDK only, no ABI change): default methods on `soulshale_plugin::slots::ChunkGenerator`
- `fn biomes_at(&self, positions: &[BlockPos], out: &mut [u32]) -> Option<Result<()>>` (and a
  `const`/flag so the spec sets `biomes` only when implemented),
- `fn populate(&self, chunks, entities: &mut EntitySink)` / `populate_with_data`.

Workaround until merged: call the raw ABI from one small `unsafe` module in SoulGen.

### 3. Waterfalls and placed fluids that flow — missing

Current support: plugin-written water and lava are stored as they are. Nothing marks them for
Vanilla's post-processing (fluid ticks and shape updates when the chunk becomes full), which the
built-in aquifer and spring features use. A SoulGen waterfall source next to air stays still
until a player updates it; fences, vines, walls placed by SoulGen keep wrong shapes.

Change (Soulshale PR #31): `soulshale.slots` 1.7 appends the host function
`mark_post_processing(chunk, positions)`; SDK `GenChunkView::mark_post_processing(&[BlockPos])`
in the terrain steps and population (not the biome step). Positions of the call's record area
are marked exactly like `ProtoChunk::mark_post_processing`; others are dropped. Not a `GenChunk`
field: plugins step through `Items<GenChunk>` by their own record size, so the record must not
grow.

### 4. Disable or replace single Vanilla features; ore frequencies — partial

What SoulGen needs: Vanilla trees off (SoulGen's own trees), flowers, grass, ores, lakes,
springs, geodes, fossils etc. kept; diamonds rarer than Vanilla, configurable.

Current support: `DECORATIONS` is all-or-nothing. Per feature only through data packs: the
built-in `FeatureSet` loads `worldgen/biome` and `worldgen/placed_feature` from the loaded packs,
and SoulGen's package can be a data pack (`plugin/soulgen`). Overriding e.g.
`minecraft:ore_diamond*` placed features (lower count/rarity) or tree placed features (count
0) works, but is global to the server, static (not from SoulGen's config), and only
takes effect for packs enabled at the start (to be verified with a test world).

Gap: no per-world, configurable feature filter.

Proposed change: `GeneratorSpec` 1.7 appends
`features: Option<fn(user, world, out: *const ListSink<GenFeatureRule>)>`, asked once per
instance before the built-in `FeatureSet` is built; `GenFeatureRule { size, feature: Str
(placed feature key or `#tag`), action: u32 (KEEP, SKIP, SCALE), scale: f32 }`. The host applies
it in `FeatureSet::load_with`, which already adjusts feature lists for flat worlds. Ore counts
then come from SoulGen's config; trees are skipped by key.

### 5. Rivers carved deep and big oceans — OK (with need 1)

Carving rivers several blocks deep is SoulGen's own terrain (its density or heights) plus its
water in the `NOISE` hook. Needs no API beyond 1 and 3. Design constraints from built-in
structures: ocean monuments need `deep_ocean` biomes and a floor below their base (Y 39);
shipwrecks and ruins use `OCEAN_FLOOR_WG`, which the host computes from the blocks.

### 6. Trees larger than the 3×3 populate area — OK (pattern, no API)

`POPULATE` writes only inside the 3×3 chunks around the centre (Vanilla's feature write radius
1); a tree rooted in the centre chunk may reach 16 blocks past its border. Larger trees work
without API change if SoulGen places them deterministically: each chunk computes every tree
whose crown reaches it (origins from seed and position, ground height from SoulGen's own terrain
function) and writes only its own part. A wider write radius would enlarge the generation
pyramid for every world and is not proposed.

### 7. Biomes — OK

`BIOMES` plugin part writes 4×4×4 cells; every vanilla biome key is in `GenWorld::biomes`.
Mobs (`MOBS` built-in) and natural spawns follow the chunk's biomes. Requires need 2 for
structures.

### 8. Heightmaps and light — OK

The host derives world generation heightmaps from the blocks after the terrain step
(`finish_terrain`) and computes light after the features step; plugins never write either.
To verify with SoulGen's first terrain that heightmaps are correct when the plugin does `NOISE`
alone.

### 9. Spawn point — partial

A world generated by a plugin searches its spawn from chunk 0,0 on generated surface
(`search_initial_spawn`); with need 1 A it uses Vanilla's spawn targets on SoulGen's climate.
A fixed spawn exists only for worlds a plugin creates (`world_create_flag::SPAWN`), not for the
default world of the `chunk-generator` slot. If 0,0 is deep ocean the search walks far.

Proposed change (low): `GeneratorSpec` appends `spawn: Option<fn(user, out: *mut BlockPos) -> Status>`
(Bukkit's `getFixedSpawnLocation`), asked once for a new world.

### 10. World and config access — partial

`GenWorld` has seed, dimension, min Y, height, world name, generator id
(`plugin:soulgen:<id>` selects a SoulGen preset) and biome keys; SoulGen's config lives in
`plugins/soulgen/`. Missing: the world's folder (for per-world caches, e.g. a precomputed river
network) and sea level. Proposed: `GenWorld` 1.7 appends `dir: Str`, `sea_level: i32`.

### 11. Memory and threading of generator calls — OK, with a cost to watch

- Many threads call the instance at once; SoulGen keeps per-thread scratch (thread-local or a
  pool) and immutable shared tables; no locks on the hot path.
- The host allocates the dense arrays per call: terrain 16×16×384×4 B = 384 KiB per chunk;
  populate 9 chunks = 3.4 MiB per area, 4 areas per call ≈ 14 MiB per thread, copied in and
  out (also unchanged chunks are compared). On 6 cores that is ≈ 85 MiB of short-lived memory
  plus the copy time. Proposed (only if SoulGen's benchmarks show it): `GenStepMask` 1.7
  appends `populate_min_y`, `populate_max_y` so the host copies only the Y band SoulGen
  populates (trees, surface), and the bridge reuses its buffers between calls.
- A failing call stops generation of that world for good (`failed`): SoulGen must never return
  errors for recoverable cases.

### 12. Block ids — OK

Numeric block state and biome ids are those of the plugin's declared data version; SoulGen
resolves every state once at `create` (`BlockState::parse`).

### 13. Caves of SoulGen's own — missing (#95)

Plugin density functions can only replace a named function or router field, and only the
climate, depth, chunk surface and final density fields of the router. Vanilla's deep caves
ignore `sloped_cheese`, so SoulGen cannot shape them without copying Mojang's formulas. The
cave overhaul ([caves.md](caves.md), section 2) needs: plugin density functions that wrap the
function they replace (receive its values), every router field as a target (the aquifer's
barrier, floodedness, spread, lava and exclusion, the ore veins), structure piece boxes in the
terrain steps, and carver rules (scale or skip carvers per biome and chunk).

## Summary of proposed Soulshale changes (one PR each, against `dev`)

| # | Change | Kind | Unblocks |
|---|--------|------|----------|
| 1 | Plugin density functions + `GeneratorSpec.noise_settings` | `soulshale.slots` 1.7, worldgen | caves, aquifers, ore veins, structure heights, beards, surface, spawn |
| 2 | SDK: `biomes_at`, `populate`, `populate_with_data` | SDK only | structures in SoulGen biomes, entities |
| 3 | `slots.mark_post_processing` (PR #31) | 1.7 function | waterfalls, connected blocks |
| 4 | `GeneratorSpec.features` filter | 1.7 field | Vanilla trees off, rarer diamonds, per world and configurable |
| 9 | `GeneratorSpec.spawn` | 1.7 field | good spawn on the default world |
| 10 | `GenWorld.dir`, `sea_level` | 1.7 fields | per-world caches |
| 11 | Populate Y band | 1.7 field | RAM/CPU, only after measuring |
| 13a | Wrapping plugin density functions | slots minor | SoulGen's caverns, cave provinces |
| 13b | Every noise router field as target | slots minor | flooded and dry caves, lava lakes |
| 13c | Structure boxes in the terrain steps | slots minor | carving that keeps clear of structures |
| 13d | Carver rules | slots minor | quiet-rock regions, chasms instead of ravines |

Alternative to 1 if rejected: `GeneratorSpec.heights`, preliminary surface from blocks,
carvers without built-in surface, structure pieces in the terrain call.
