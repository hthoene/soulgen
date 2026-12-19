<h1 align="center">SoulGen</h1>

<p align="center">
  <b>Breathtaking overworlds for Soulshale.</b><br>
  A native Rust plugin for <a href="https://github.com/hthoene/soulshale">Soulshale</a> that generates big, beautiful
  landscapes, made to be the world generator of survival servers.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/status-early%20development-e2ac3f" alt="Status: early development">
  <img src="https://img.shields.io/badge/Minecraft-26.4.1-62b47a" alt="Minecraft 26.4.1">
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/rust-1.99-dea584?logo=rust" alt="Rust 1.99"></a>
</p>

<p align="center">
  <img src="docs/images/birch-lake-below-cliff.webp" width="100%" alt="A clear lake in a flowery birch meadow below a tall stone cliff">
</p>

<p align="center">
  <a href="#goals">Goals</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#previews">Previews</a> ·
  <a href="#build">Build</a> ·
  <a href="#documentation">Documentation</a>
</p>

> **Early development.** SoulGen does not generate playable terrain yet. The world model and its
> previews exist; the connection to Soulshale's terrain is being built. See the
> [roadmap](docs/ROADMAP.md).

## Goals

- **Big landscapes.** Continents and wide oceans, mountains, plateaus and calm plains, inspired
  by real nature and sometimes a little exaggerated.
- **Big rivers.** Rivers carved several blocks deep into their valleys, lakes and waterfalls.
- **Realistic trees.** Every Vanilla tree type, built to look real; dense jungle with natural paths.
- **Still Vanilla to play.** Every Vanilla biome, every block of each biome and every structure
  stays. Wealth does not come easy: diamonds are rarer than in Vanilla by default.
- **Light and fast.** Very little RAM and fast chunk generation, measured from the start.
- **Configurable.** Presets and options for almost everything, with a clear error for every
  wrong value.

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

## Previews

<p align="center">
  <img src="docs/images/preview-height.png" width="49%" alt="Preview: terrain height of an 8192 × 8192 block area">
  <img src="docs/images/preview-water.png" width="49%" alt="Preview: oceans and water depth of the same area">
</p>

<p align="center"><sub><b>Preview</b> of the current placeholder world model (seed 1, 8192 × 8192 blocks):
terrain height and water depth, drawn straight from the generator. The real terrain will look
different.</sub></p>

## Build

SoulGen is a [Rust](https://rustup.rs) workspace; the toolchain is pinned in
`rust-toolchain.toml`.

```sh
cargo build --release -p soulgen-plugin   # the Soulshale plugin (a shared library)
scripts/check.sh                          # formatting, clippy and tests
```

Put the plugin library from `target/release/` into Soulshale's `plugins/` folder and choose it
for a world with `generator = "plugin:soulgen"` (or `plugin:soulgen:<preset>`).

Previews of the world model need no server:

```sh
cargo run --release -p soulgen-render -- fields --seed 1 --out previews
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md): how SoulGen shapes Soulshale's generator
- [Roadmap](docs/ROADMAP.md): what is built in which order
- [Code guidelines](docs/CODE_GUIDELINES.md): how the code is written
- [Vanilla inventory](docs/vanilla-inventory.md): the blocks every Vanilla biome must keep

## Disclaimer

SoulGen is not an official Minecraft product and is not approved by or associated with Mojang
or Microsoft. It contains no Minecraft code or assets.
