<h1 align="center">SoulGen</h1>

<p align="center">
  <b>Breathtaking overworlds for Soulshale.</b><br>
  A native Rust world generator for <a href="https://github.com/hthoene/soulshale">Soulshale</a>: big, lively
  fantasy landscapes that still play like Vanilla survival.
</p>

<p align="center">
  <a href="https://github.com/hthoene/soulgen/releases"><img src="https://img.shields.io/github/v/release/hthoene/soulgen?sort=semver&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Minecraft-26.4.1-62b47a" alt="Minecraft 26.4.1">
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/rust-1.99-dea584?logo=rust" alt="Rust 1.99"></a>
</p>

<p align="center">
  <img src="docs/images/birch-lake-below-cliff.webp" width="100%" alt="A clear lake in a flowery birch meadow below a tall stone cliff">
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#building-from-source">Building</a> ·
  <a href="#documentation">Documentation</a>
</p>

## Features

- **Fantasy nature.** Nature first, with much more going on: clearings, flower patches, groves
  and ponds in every biome, and rare highlights all over the world: floating islands with
  waterfalls, giant arches and overhangs, giant trees, giant mushroom forests, crystal fields,
  glowing lakes and grottos, volcanoes and hot springs. Never on a grid: they come at random,
  sometimes in clusters, sometimes after long quiet stretches.
- **Big landscapes.** Continents and wide oceans with shelves, trenches and islands; mountains,
  plateaus, mesas, canyons and calm plains; large, coherent biomes.
- **Big rivers.** Rivers carved several blocks deep into their valleys, lakes, and waterfalls
  where water really falls over an edge.
- **Trees worth looking at.** Every Vanilla tree type, built with more shapes and sizes; dense
  jungle with natural paths.
- **Still Vanilla to play.** Every Vanilla biome, every block of each biome and every structure
  stays, and structures sit naturally in the landscape. Wealth does not come easy: diamonds are
  half as common as in Vanilla by default, and ores follow regional geology.
- **Light.** Needs no more memory than Vanilla's generator, measured with a repeatable
  pregeneration benchmark, and is tuned for speed.
- **Configurable.** Presets and options for almost everything, with a clear error for every
  wrong value. Prefer it realistic? The `calm` preset turns the fantasy elements off.

## Screenshots

### Landscapes and rivers

<p align="center">
  <img src="docs/images/forest-hills-overlook.webp" width="49%" alt="View from a cliff over wide forested hills">
  <img src="docs/images/mangrove-river.webp" width="49%" alt="A wide river with lily pads winding through a mangrove forest">
</p>
<p align="center">
  <img src="docs/images/swamp-creek.webp" width="49%" alt="A creek with lily pads and bamboo at the edge of a swamp">
  <img src="docs/images/dark-forest-clearing.webp" width="49%" alt="A mossy boulder in a sunlit clearing of a dark forest">
</p>
<p align="center"><sub>Forested hills from a cliff · a mangrove river · a swamp creek · a clearing in a dark forest</sub></p>

### Fantasy highlights

<p align="center">
  <img src="docs/images/giant-tree.webp" width="49%" alt="A giant tree towering over a savanna-like hillside">
  <img src="docs/images/giant-mushroom-forest.webp" width="49%" alt="A forest of giant mushrooms at sunset">
</p>
<p align="center">
  <img src="docs/images/glowing-grotto.webp" width="49%" alt="A mossy grotto lit by hanging glow berries">
</p>
<p align="center"><sub>A giant tree · a giant mushroom forest at sunset · a grotto lit by glow berries</sub></p>

## Installation

SoulGen makes **new** worlds. A world that already exists keeps the generator it was made with.

1. Download `soulgen-<version>.soul` from the [releases](https://github.com/hthoene/soulgen/releases). One file works on
   Linux, Windows and macOS. The release says which Soulshale version it needs.
2. Put it into the `plugins/` folder of your server.
3. Add this to `soulshale.toml`:

   ```toml
   [worlds."minecraft:overworld".generation]
   generator = "plugin:soulgen"         # the default preset
   # generator = "plugin:soulgen:calm"  # the calmer, realistic look
   ```

4. Start the server without an old world. If you have one, move its folder away first and keep it safe.

**It works when** `/plugins` lists SoulGen, and you see its landscape around you.

### Recommended

SoulGen's landscapes are made to be seen from afar. For the best experience:

- **[Soulshale Distant](https://github.com/hthoene/soulshale-distant):** the Soulshale plugin that
  sends far-away terrain to players with the [Distant Horizons](https://modrinth.com/mod/distanthorizons) mod, so
  they see mountains, rivers and highlights far beyond the normal view distance.
- **[Complementary Reimagined](https://modrinth.com/shader/complementary-reimagined):** a client
  shader pack (via [Iris](https://modrinth.com/mod/iris)) that brings out the light, water and
  colours of the terrain.

## Configuration

A world takes the built-in preset named in its generator (`default`, `calm` or
`vanilla_caves`). To change it, put a file `plugins/soulgen/overworld/presets/<preset>.toml` on
the server that names only what it changes:

```toml
[ores]
diamond = 0.3        # diamonds: 0.3 × Vanilla instead of 0.5

[fantasy]
intensity = 0.5      # half as many fantasy highlights
```

Unknown keys and values out of range refuse the world with every problem listed. A new world
pins its configuration to `plugins/soulgen/overworld/worlds/<world>.toml`, so later edits to a
preset never cut seams into it. Every option: [configuration reference](docs/config-reference.md).

## Building from source

SoulGen is a [Rust](https://rustup.rs) workspace; the toolchain is pinned in
`rust-toolchain.toml`.

```sh
cargo build --release -p soulgen-plugin   # the plugin: target/release/libsoulgen_plugin.so
scripts/check.sh                          # formatting, clippy and tests
```

SoulGen needs Soulshale 0.1.0-beta.37 or newer (plugin API `soulshale.slots` 1.14) and builds
against that release.
`scripts/build-soulshale.sh` builds a matching Soulshale server together with the plugin.

Maps of the world model need no server:

```sh
cargo run --release -p soulgen-render -- fields --seed 1 --out previews
```

## Documentation

- [Configuration reference](docs/config-reference.md): every option and preset
- [Architecture](docs/ARCHITECTURE.md): how SoulGen shapes Soulshale's generator
- [Fantasy nature](docs/design/fantasy-nature.md): the look, its highlights and their balance
- [Ore provinces](docs/design/ore-provinces.md): how ores follow regional geology
- [Vanilla inventory](docs/vanilla-inventory.md): the blocks every Vanilla biome must keep
- [Roadmap](docs/ROADMAP.md) · [Code guidelines](docs/CODE_GUIDELINES.md)

## License

SoulGen is licensed under the [Apache License 2.0](LICENSE) (see also [NOTICE](NOTICE)).

## Disclaimer

SoulGen is not an official Minecraft product and is not approved by or associated with Mojang
or Microsoft. It contains no Minecraft code or assets.
