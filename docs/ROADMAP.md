# SoulGen roadmap

Work packages in order. Each is finishable on its own and lands as one change (Soulshale PRs:
one PR each against `dev`, merged by the owner). Design: [ARCHITECTURE.md](ARCHITECTURE.md).

```mermaid
flowchart LR
    S1[S1 SDK hooks] --> S2[S2 density functions] --> C3[C3 plugin integration]
    S1 --> S4[S4 feature rules]
    C1[C1 core foundations] --> C4[C4 headless fields] --> W1[W1 continents, oceans]
    C2[C2 configuration] --> W1
    W1 --> W3[W3 landforms] --> W4[W4 drainage]
    W1 --> W2[W2 climate, biomes]
    W4 --> W5[W5 rivers, lakes, waterfalls]
    C3 --> W2 & W5 & W6[W6 guarantee checks]
    S3[S3 post-processing marks] --> W5
    W5 --> W7[W7 surface] --> W9[W9 jungle, paths]
    S4 --> W8[W8 trees] --> W9
    S4 --> W10[W10 ores, tuning]
    T1[T1 renderer] --> W6
    T3[T3 test server] --> W6
    W9 & W10 & W6 --> W11[W11 presets with the user] --> R1[R1 performance pass]
```

## Milestones

| Milestone | Packages | What the user sees |
|---|---|---|
| M1 Field previews | C1, C2, C4, W1, W3, T1 | maps and cross-sections of continents, oceans, mountains from SoulGen alone |
| M2 Playable terrain | S1, S2, C3, W2, W4, W5, W6, T3 | a joinable world on SoulGen terrain with rivers, all biomes and structures |
| M3 Beautiful | S3, S4, W7, W8, W9, W10 | trees, jungle paths, waterfalls, beaches, rarer diamonds |
| M4 Ready | W11, R1 | tuned presets, measured speed and RAM on the test server |

## Soulshale PRs

| # | Package | Content | Depends on |
|---|---|---|---|
| S1 | SDK generator hooks (#10121) | `ChunkGenerator::biomes_at`, `populate` with entities and block entities, builder for opt-in, `GenChunkView::parts` (blocks and biomes borrowed together). SDK only | – |
| S2 | Plugin density functions | `slots` 1.7: `density_function` registers `<plugin>:<name>` types (batch sampler, bounds); `GeneratorSpec` gets a map "named density function or router field → plugin type" applied to the instance's built-in generator; host batches samples per cell corners and columns. Needs the owner's agreement first (feature) | S1 |
| S3 | Post-processing marks | `GenChunk` marks positions for fluid ticks and shape updates (flowing waterfalls, connected blocks) | S1 |
| S4 | Feature rules | `GeneratorSpec` feature rules (skip / scale placed features by key or tag) per instance | S1 |
| S5 | Fixed spawn | `GeneratorSpec.spawn` for the default world | S1 |
| S6 | World folder, sea level | `GenWorld.dir`, `sea_level` | S1 |
| S7 | Populate Y band | only if the benchmarks show the array copy matters | R1 |

S5–S7 are optional; SoulGen works without them.

## SoulGen packages

| # | Package | Content | Depends on |
|---|---|---|---|
| T1 | Renderer (#4) | region file reader `soulgen-anvil`, top-down maps, cross-sections, 3D renders; field maps via C4 | skeleton |
| T2 | Benchmarks | micro benchmarks per hot crate; pregen chunk rate and RSS against a Vanilla world (`scripts/bench-pregen.sh`) | skeleton |
| T3 | Test server | Soulshale with the plugin on the user's machine (6 cores, 4 GiB), joinable; scripted pregen of a test area | C3 for SoulGen terrain |
| #5 | Coverage inventory and checker | Vanilla biome → blocks inventory; checker over region files | T1 reader |
| C1 | Core foundations | noise (gradient 2D/3D, fractal, ridged, domain warp, cell), cache (sharded LRU + `OnceLock`), per-thread scratch and column cache, golden/determinism test helpers, benchmarks | skeleton |
| C2 | Configuration | layering defaults < preset < file, presets by generator id, validation framework with paths, pinning per world, option reference | skeleton |
| C3 | Plugin integration | density functions exported through S2, hooks wired, config files read, world refused with a clear message on errors | S1, S2, C2 |
| C4 | Headless fields | world model sampling API for tools: height, water, rivers, climate, landform per column and area | C1 |
| W1 | Continents and oceans | continent cells, coast distance, shelves, deep ocean, trenches, islands, mushroom islands | C1, C2, C4 |
| W2 | Climate and biomes | climate inputs covering Vanilla's whole biome table, river and ocean variants, cave biomes; biome census tool | W1, C3 |
| W3 | Landforms | role trait and registry; plains, hills, mountains, plateaus, mesas, canyons, exaggerated forms; blending | W1 |
| W4 | Drainage | per continent: lattice, priority flood, lakes, flow accumulation, erosion, river graph, water levels | W1, W3 |
| W5 | Rivers, lakes, waterfalls | per tile: curves and meanders, valley profile in the density, water hook, waterfalls and plunge pools, estuaries | W4, C3 (S3 for flowing falls) |
| W6 | Guarantee checks | one command on a pregenerated test world: biome census, block coverage (#5), `/locate` of every structure, ore counts vs Vanilla | C3, T1, T3, #5 |
| W7 | Surface | riverbeds, banks, beaches and cliffs, rocky slopes | W5 |
| W8 | Trees | tree species role; realistic trees for every Vanilla tree type (oak, birch, spruce, jungle, acacia, dark oak, mangrove, cherry, pale oak, azalea) using at least all blocks of Vanilla's; cross-chunk placement; Vanilla trees off by rule | S1, S4, C3 |
| W9 | Jungle and paths | dense jungle layers, path network kept free of trees, path surface | W7, W8 |
| W10 | Ores and tuning | feature rules from the configuration: diamonds 0.5× default, every ore scalable | S4, C3 |
| W11 | Presets | `default`, `calm`, `epic` tuned with the user from renders | W6, W9, W10 |
| R1 | Performance pass | budgets of ARCHITECTURE section 9 measured on the test server; fixes | W11, T2 |

Before S2 is merged, work goes to M1 (fields and previews need no server). If S2 is refused,
C3 switches to the fallback of ARCHITECTURE section 1 (own terrain step, re-implemented caves,
aquifers and ore veins, host hooks for structure heights) and W1–W5 stay as they are.
