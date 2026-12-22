# SoulGen architecture

SoulGen is a native Rust plugin (cdylib) for Soulshale that generates the overworld. Its goal
is landscapes: big continents and oceans, mountains, deep river valleys, waterfalls, dense
jungle with paths, realistic trees. It adds no structures, and it keeps the world fully
playable: every Vanilla biome, every block of each biome, every structure, ores rarer than
Vanilla where configured.

This document fixes the design before features are built. [CODE_GUIDELINES.md](CODE_GUIDELINES.md)
says how the code is written, [ROADMAP.md](ROADMAP.md) in which order it is built. The analysis
of Soulshale's generator API this design rests on is
[design/soulshale-api-gaps.md](design/soulshale-api-gaps.md) (#6).

## 1. The central decision: shape Vanilla's engine, do not replace it

Soulshale generates a chunk in steps (`gen_step`): biomes, noise (terrain shape with noise
caves, aquifers and ore veins), surface rules with carvers, features with structures, mobs. A
plugin generator chooses per step whether the built-in part runs, and may add its own part,
which runs right after the built-in one.

The terrain shape cannot simply be replaced (plugin `NOISE`): the built-in noise step also
makes noise caves, aquifers and ore veins, and structures (villages, outposts, ruins, ancient
cities) take their heights and terrain adaptation (the "beard") from the built-in terrain. A
plugin terrain makes villages float, removes caves and raw ore blocks and leaves the surface
rules looking at the wrong ground.

**SoulGen therefore supplies its terrain and climate as density functions** that replace the
inputs of the built-in noise router (offset, factor, jaggedness, the 3D terrain density;
continents, erosion, ridges, temperature, vegetation, and the biome depth, which counts
from a level below high ground so cave biomes reach bedrock). Everything built-in then follows
SoulGen's terrain and climate by itself: biome choice, noise caves, aquifers, ore veins,
surface rules, carvers, features, structure placement and beards, `/locate`, the spawn search.
SoulGen adds only what Vanilla's engine cannot express: water of rivers and lakes above sea
level, waterfalls, riverbeds and paths, its own trees.

This needs one Soulshale extension (ROADMAP, PR S2): plugin density function types and a
per-generator map "router input → plugin density function". It is additive to the plugin ABI.
SoulGen never ships a copy of Vanilla's `noise_settings` (Mojang data): it names the inputs it
replaces, the host keeps the rest of the dimension's router.

Rejected alternative (kept as fallback if S2 is not accepted): SoulGen generates the terrain
itself and re-implements caves, aquifers and ore veins, plus host hooks for structure heights
and beards (gap analysis, alternative B). It doubles the terrain model and loses exactness.

## 2. Who does what

| Step (`gen_step`) | Built-in part | SoulGen's part | Why |
|---|---|---|---|
| `BIOMES` | on | none | Vanilla's biome table on SoulGen's climate: every biome exists, structures and `/locate` agree |
| `NOISE` | on, with SoulGen's density functions | hooks: cliff faces broken up block by block; water of rivers and lakes above sea level, waterfalls | Vanilla's caves, shifted per cave province through the wrapped cave functions (more passages, halls or quiet rock); aquifers, ore veins and beards stay Vanilla's |
| `SURFACE` (+ carvers) | on | hook: riverbeds, banks, cliff faces | every biome's surface blocks stay; SoulGen refines |
| `CAVES` | on | none | carvers run on the shaped terrain |
| `DECORATIONS` | on, filtered (PR S4) | none | flowers, grass, ores, geodes, springs, ...; Vanilla trees off where SoulGen grows its own; ores scaled per region ([ore provinces](design/ore-provinces.md)), diamonds 0.5× |
| `STRUCTURES` | on | none | every structure, unchanged |
| `POPULATE` | – | trees, jungle paths (tread, undergrowth), waterfall details, cave walls of sandstone, volcanic and frozen provinces | after features, on the 3×3 chunks around each chunk |
| `MOBS` | on | none | spawns follow the biomes |
| `BEDROCK` | – (built-in surface makes it) | none | |

```mermaid
flowchart LR
    subgraph SoulGen
        M[World model<br/>continents, climate,<br/>hydrology, landforms]
        D[Density functions]
        HN[Noise hooks<br/>cliff faces, river and lake water]
        HS[Surface hook<br/>riverbeds, banks]
        HP[Populate hook<br/>trees, paths]
        FT[Feature tuning]
        M --> D & HN & HS & HP
    end
    subgraph Soulshale per chunk
        B[Biomes] --> N[Noise: terrain, caves,<br/>aquifers, ore veins, beards]
        N --> S[Surface rules, carvers]
        S --> F[Features, structures]
        F --> P[Populate] --> L[Light, mobs]
    end
    D -. sampled by .-> B & N
    HN -. after .-> N
    HS -. after .-> S
    FT -. filters .-> F
    HP -. in .-> P
```

## 3. Crates

| Crate | Depends on | Holds |
|---|---|---|
| `soulgen-noise` | – | hashing, gradient and cell noise, fractal sums, domain warp; pure functions |
| `soulgen-core` | noise | ids and `Resolver`, `ChunkData`, `Density`, `Hook`, `Pipeline`, caches, headless runs |
| `soulgen-config` | serde, toml | the configuration framework: option tables (`options!`), sections, layering, presets, validation, pinning, reference; no module's options |
| `soulgen-world` | core, noise, config | the modules (section 4) with their config sections, the schema of them all (`config::schema`) and `build`, which makes a world's pipeline |
| `soulgen-plugin` | core, config, world, `soulshale-plugin` | the cdylib: registration, `ChunkGenerator` adapter, density function export, config files |
| `soulgen-anvil` (#4) | – | read-only region file reader for tools |
| `tools/*` | the above | renderer (#4), coverage checker (#5), benchmarks |

Only `soulgen-plugin` knows Soulshale. Everything else runs headless, which keeps tools and
tests fast and the core portable.

## 4. Modules and extension

A module owns one concern of the world. The built-in ones, in dependency order:

```mermaid
flowchart LR
    C[continents] --> CL[climate] --> H[hydrology] --> LF[landforms] --> SI[sites] --> T[terrain] --> SU[surface] --> FL[flora]
    C --> H
    C --> T
    H --> T & SU & FL
    TU[tuning]
```

| Module | Output |
|---|---|
| `continents` | land/ocean, coast distance, large-scale height, shelves, deep ocean, islands |
| `climate` | temperature, humidity, continentalness, erosion, ridges: the biome inputs |
| `hydrology` | per continent: drainage, river graph, lakes; per tile: river curves, widths, water levels, waterfalls |
| `landforms` | shapes of land (plains, hills, mountains, plateaus, mesas, canyons, karst, ...), blended by weight |
| `terrain` | the density functions (continents + landforms + valleys) and the noise hooks (cliff faces broken up block by block, water) |
| `surface` | the surface hook (riverbeds, banks, cliffs) |
| `flora` | trees and vegetation (populate hook), jungle path network |
| `sites` | level building ground, blended into the land, where Vanilla's surface structures may start (villages, outposts, mansions, temples, igloos, swamp huts, camps): the same `random_spread` candidates as the host's placement; rugged or flooded sites stay untouched |
| `tuning` | the feature rules for the built-in features (trees off, ores scaled) |

Rules:

- **Roles are traits in `soulgen-core`**, introduced with the first module of each role
  (`Continents`, `Climate`, `Hydrology`, `Landform`, `SurfacePart`, `TreeSpecies`, ...).
  Single-choice roles (continents, climate, hydrology) have one implementation per world;
  list roles (landforms, surface parts, tree species, decorators) have any number.
- **A registry** in `soulgen-world` maps a name to a factory
  `fn(&Section, &BuildContext) -> Result<Box<dyn Role>>`. The configuration names modules and
  their parameters; `build` resolves them once per world.
- **Adding a module** is a file (or a crate) implementing a role, one registry line, its config
  section with defaults and validation, its doc comment and a test. No change to core or to
  other modules.
- **Dependencies point one way**: a module reads the outputs of earlier modules through their
  role traits, never their internals, and never a later module.
- **Compiled in, not loaded**: modules are Rust code linked into the plugin. No dynamic loading
  or scripting: it would cost speed and safety for little gain; extending means adding a crate.
- **Each module draws randomness only from its own seed** (`WorldSeed::derive("rivers")`), so a
  new module never changes what others generate.

## 5. Rivers

Rivers are the special-attention feature: large, carved several blocks deep, flowing downhill,
always reaching an ocean (or a lake).

Rivers need a global view: where water flows depends on the land far upstream. An unbounded
world has no "whole map", so SoulGen bounds the problem with **finite continents**: the world
is a jittered grid of continent cells (default 8192 blocks, configurable); each cell holds one
continent, an archipelago or open ocean, and its land stays inside the cell with an ocean margin.
The drainage of a continent is then computed from its cell alone, once, on a coarse lattice.

```mermaid
flowchart TB
    A[Continent cell: coarse lattice<br/>64-block spacing, height from continents + landforms] --> B[Priority flood from the coast:<br/>one downhill receiver per node; large, deep depressions<br/>stay lakes, the others are cut open]
    B --> C[Flow accumulation with rainfall from climate]
    C --> D[Light stream-power erosion on the lattice:<br/>dendritic valleys]
    D --> E[River graph: nodes over a catchment threshold,<br/>width and depth from the flow, Strahler order]
    E --> F[Water level per node: never rising downstream,<br/>sea level at the mouth; drops over a limit become waterfalls]
    F --> G[Per 256-block tile: curves through the nodes with meanders,<br/>a pure function of each edge: seamless between tiles]
    G --> H[Density: valley profile around the curve]
    G --> I[Noise hook: water from bed to level, waterfalls]
    G --> J[Surface hook: gravel, sand, clay, mud beds and banks]
```

- **Depth and width**: from the river's flow (its catchment, weighted by rainfall), growing
  with its square root: small streams 2–4 blocks wide and 2–3 deep, big rivers 20–40 wide and
  8–12 deep in a wider valley with a floodplain. Configurable in `[rivers]`.
- **Courses**: river nodes wander sideways with a slow noise and are smoothed along the river
  (upstream: the tributary with the most flow), so courses lose the lattice's steps. Each reach
  is a Hermite curve whose tangents are shared at the nodes (Catmull-Rom: from the main
  tributary to the receiver), swung by a meander that vanishes at both ends: wide on flat
  land, none on steep land, never tighter than the river is wide (`soulgen_core::course`).
- **Water levels**: Minecraft water is flat. A river is a chain of flat reaches; gentle slopes
  become one-block steps (small rapids), drops above the waterfall threshold become waterfalls
  with a plunge pool: the level holds until the fall and drops at once, the valley walls step
  down with it. Below sea level the built-in aquifer fills the channel with the sea.
- **Water**: the noise hook cuts each channel to its bed along the exact course (the terrain's
  4-block lattice only hints at narrow streams), fills it to the river's level, fills lakes and
  channel edges where the terrain lies below the water, and marks water above a step in the
  level for post-processing (S3), so rapids and waterfalls flow when the chunk is full. The bed
  lies at least a block below the water's whole-block surface everywhere, also right below a step
  and in a braided river's main thread, so no river breaks up into ponds; `soulgen-render rivers`
  checks that in a generated world (closed steps and dry gaps per km).
- **Lakes**: depressions the flood fills that are large and deep enough (smaller ones are cut
  open and drain as rivers); their level is the outlet's height, lowered to the land sampled
  along their shore, and their shoreline follows the terrain. River levels are likewise kept
  below the land sampled along each reach, so water stands above the ground nowhere.
- **Mouths**: the river widens into an estuary at the coast (`rivers.estuary_widening`).
  Where its level is near the sea's, neither banks nor channel floors raise the ground, so
  the mouth opens into the sea instead of behind thin dams. A river's last node may lie behind
  the beach or in the land its delta builds, so an outlet takes it on to where the sea lies open,
  and a delta's side arms branch off to there: reaches as every other, cut block by block. A
  hollow below the sea's level that no sea reaches is land the river runs through, not its end.
  Ravines the carvers cut at the sea's level in low land by the coast close over
  (`surface.close_flooded_rifts`), so nothing there looks like a river that ends in the sand.
- **Valley shapes** of neighbouring reaches meet in a smooth minimum, and floodplains bend
  into their walls, so valleys have no creases or sharp edges.
- **Biomes**: the climate module lowers the ridges input along rivers, so Vanilla's table
  chooses `river` / `frozen_river` there.
- **Cost**: a default continent plan has about 30k lattice nodes and takes about 0.2 s, computed
  once by the first thread that needs it. The finished plan keeps only its river and lake nodes
  (about 25 KiB), so the cache holds the plans of the about 50 continents a new world's start
  asks for: the server looks for the biomes of 128 strongholds up to 24 000 blocks away, on
  every thread at once.
- **Queries**: `WorldModel::water_bodies` lists the river reaches and lakes of an area, for
  tools and for siting structures and paths beside the water.

## 6. Oceans

Oceans are what lies between continents, so they are large by construction.

- Profile from the coast distance (from the continent cell's shape, `t = f1 / f2` bent by
  warping and coast noise): beach or cliff, continental shelf (sea level −5 to −25), slope, deep
  ocean floor (−35 to −55), with trenches, seamounts and volcanic islands from noise. A soft
  limit keeps continents' coasts and a pull near the cell border keeps their shelves inside the
  cell, so neighbouring cells meet on the same deep floor without seams.
- Ocean biomes follow from SoulGen's continentalness (deep vs. normal) and temperature (warm,
  lukewarm, cold, frozen). At sea continentalness follows the water depth (shelf: ocean, beyond
  the slope: deep ocean), on land the coast distance; mushroom islands are rare islands far out
  in the deep ocean whose surroundings get continentalness −1.15 (below −1.05: mushroom fields).
- Structures need: deep ocean areas wide enough for monuments, floors for shipwrecks and ruins
  (the host derives `OCEAN_FLOOR_WG` from the blocks).
- Coral reefs, kelp, seagrass, icebergs are Vanilla features of those biomes and stay.

## 7. Biomes, blocks, structures, ores: the playability guarantees

| Guarantee | How | Checked by |
|---|---|---|
| Every Vanilla biome exists | Vanilla's biome table chooses; SoulGen's climate inputs must cover its whole parameter space, including cave biomes (lush, dripstone, sulfur, ice caves, deep dark), peaks and mushroom fields | biome census of a large area per default seed (`soulgen-render census`; on a pregenerated world: ROADMAP W6) |
| Every block of each biome appears in it | surface rules, features, ore veins stay Vanilla's; what SoulGen replaces (trees) uses at least the same blocks (logs, leaves, vines, cocoa, bee nests, mangrove roots, propagules, moss, ...) | coverage checker (#5) on a generated test world against the Vanilla inventory |
| Every structure, sitting correctly | built-in structures with SoulGen's biomes, heights and beards (section 1); the `sites` module levels the ground where surface structures may start, so they sit neither across cliffs nor on steep slopes | `/locate` of every structure on a test world |
| Wealth not easy | Vanilla ore features scaled by the feature rules: diamonds 0.5× by default, every ore configurable; ore veins and loot unchanged | ore counts per volume against a Vanilla world |

## 8. Configuration

- **Format**: TOML. Files in the plugin's folder (`plugins/soulgen/`), one folder per dimension
  with its own schema (`overworld/`; the Nether and the End may follow):
  `<dimension>/presets/<name>.toml` and the pinned `<dimension>/worlds/<world>.toml` (a
  `config.toml` follows with the first option that is not per world). A dimension SoulGen does
  not generate refuses the world. A world chooses a preset by its generator id:
  `generator = "plugin:soulgen:<preset>"` (no id: `default`).
- **Layers**: built-in defaults < built-in preset (`default`, `calm`, `epic`, ...) < the
  server's preset file. Every value has a compiled-in default; a file names only what it
  changes.
- **Schema**: one typed struct per module section (`[continents]`, `[rivers]`, `[oceans]`,
  `[landforms.*]`, `[trees.*]`, `[ores]`, ...), declared next to its module with
  `soulgen_config::options!` (doc comment, default and range per field in one place;
  `deny_unknown_fields`) and `Section` (its key, cross-field rules), and registered with one
  line in `soulgen_world::config::schema`. A format `version` at the top. Modules read their
  typed section from the effective `Config` once, while building.
- **Validation**: ranges and cross-field rules per section; all problems are reported at once
  with their paths (`rivers.depth.max: 40 is above 24`). An invalid configuration refuses the
  world with that message: never a silent fallback to other terrain.
- **Pinning**: the effective configuration of a world, every value written out, is saved as
  `worlds/<world>.toml` when the world is created and used from then on (on top of the
  built-in defaults), so editing a preset or a new default never cuts seams into existing
  worlds. Re-pinning is an explicit action: deleting that file.
- **Documentation**: every option has a doc comment that is its documentation; the reference
  [config-reference.md](config-reference.md), generated from the schema, lists all options
  with defaults and ranges (a test fails when it is stale).

## 9. Memory and speed

Test server: 6 cores, 4 GiB RAM for everything. SoulGen's budget (default configuration,
release build, measured by the benchmarks of ROADMAP T2, end to end by `scripts/bench-pregen.sh`;
the numbers are targets to verify, not results):

| Item | Budget |
|---|---|
| Heap per world, steady state | ≤ 32 MiB in total |
| Continent plan cache | 64 plans, about 25 KiB each |
| Region tile cache (river curves, lakes, paths; 256×256 blocks) | ≤ 128 tiles, ≤ 96 KiB each |
| Scratch per generation thread | ≤ 512 KiB, allocated once |
| Allocation proportional to world size | none |
| SoulGen's share of the noise step (density functions) | ≤ 0.5 ms per chunk |
| Noise, surface hooks | ≤ 0.2 ms per chunk each |
| Populate hook | ≤ 0.5 ms per chunk |
| Continent plan / region tile | ≤ 200 ms / ≤ 5 ms, once each |
| Chunk rate on the test server | ≥ 90 % of a Vanilla-generated world |

How:

- **Levels of caching**, each bounded and safe to evict (recomputing gives the same result):
  1. noise: pure functions, no cache;
  2. columns: per thread, the 2D values (height, water level, river distance, climate) of the
     chunk in hand, reused by every density batch and hook for that chunk; density functions
     read them on a 4-block lattice, cached per lattice point (batches reach into neighbouring
     chunks: a per-chunk cache filled a whole chunk for one column);
  3. region tiles: shared, sharded LRU of `Arc<Tile>`; a per-key `OnceLock` computes each
     tile once outside the lock while other threads wait for it;
  4. continent plans: the same pattern, few entries.
- **Density functions are mostly 2D**: the 3D terrain density is a column value plus a cheap
  vertical term; 3D noise only where landforms ask for overhangs and arches.
- **Batches**: the host samples density functions on whole batches (cell corners of a chunk),
  never per block. Hooks loop over columns, then Y, writing ids resolved at build time.
- **No allocation on the hot path** in steady state; no locks other than the cache maps; no
  threads of our own: the server's world generation threads call SoulGen concurrently, the
  model is immutable and `Send + Sync`.
- **The host's cost**: it copies chunk arrays in and out of every plugin step (populate: 3×3
  chunks per area). SoulGen enables a step only when a module needs it; a Y band for populate
  is proposed to Soulshale only if the benchmarks show the copy matters.

## 10. Determinism

Everything SoulGen generates is a function of (seed, effective configuration, position) only:
not of generation order, thread count, cache state, time or platform.

- Randomness from `hash::derive(seed, name)` and coordinate hashes; no RNG state shared between
  chunks.
- No `std::collections::HashMap`/`HashSet` (random iteration order; clippy forbids them).
- Floating point: basic operations only, or `libm` for transcendental functions (the same bits
  on every platform); no `mul_add` (fused rounding differs).
- Tests: the same tile in different orders and thread counts gives the same hash; golden
  hashes of fields for fixed seeds. Changing a golden is a deliberate change of all worlds and
  bumps the configuration version.

## 11. Headless generation and tools

- **Fields** (fast, pure SoulGen): `soulgen-core` and the world model run without a server.
  Tools render height, water, rivers, climate and landform maps and cross-sections of a
  thousand chunks in seconds. This is how terrain is tuned and shown to the user.
  `soulgen_core::field::WorldModel` is the interface (per column and per area, batched,
  multithreaded, only the fields asked for); `soulgen_world::model::Model` composes the modules
  into it; `soulgen-render fields --seed N` draws its maps as PNG.
- **Full worlds** (exact): a Soulshale server with the plugin pregenerates an area
  (`/soulshale pregen`) and the renderer (#4) and coverage checker (#5) read its region files.
  Used for the guarantees of section 7 and for screenshots of the real world.
- Benchmarks: micro benchmarks per crate (noise, columns, tiles, plans) and the chunk rate of a
  pregen run against a Vanilla world on the same machine.

## 12. Failure behaviour

A failing generator call stops all generation of its world in Soulshale. Therefore errors exist
only while building (unknown block, invalid configuration: the world refuses to start with a
clear message); generation itself cannot fail and never panics. Out-of-range input (positions
outside the arrays, unexpected biome ids) is skipped, not reported.

## 13. Soulshale changes

All as clean PRs against Soulshale `dev`, one topic each, ABI changes additive (ROADMAP lists
them): S1 SDK hooks (biome lookup, populate, blocks and biomes borrowed together), S2 plugin
density functions with per-generator router overrides, S3 post-processing marks (flowing
waterfalls), S4 per-generator feature rules, S5 fixed spawn, S6 world folder and sea level.
All are merged and released: SoulGen builds against Soulshale 0.1.0-beta.36 (pinned in
`Cargo.lock`, needs `soulshale.slots` 1.13), or against `dev` when it needs newer API. While a PR
SoulGen needs is open, the dependency points at a Soulshale branch merging the open PR
branches into `dev` instead, so SoulGen never waits for a merge.
