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
  <a href="#goals">Goals</a> ·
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
