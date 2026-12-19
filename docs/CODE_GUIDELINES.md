# SoulGen code guidelines

These rules are modelled on Soulshale's (`AGENTS.md`, `CONTRIBUTING.md`, `clippy.toml`,
`rustfmt.toml`, `deny.toml`) and sharpened where a world generator needs more (speed, memory,
determinism). Rules marked **[checked]** are enforced by `scripts/check.sh`; the others are
checked in review.

## 1. The check

```sh
scripts/check.sh
```

runs every step, even after one failed, and fails if any did:

1. `cargo fmt --all --check` **[checked]**
2. no source file over 1000 lines **[checked]**
3. `cargo clippy --workspace --all-targets --locked -- -D warnings` **[checked]**
4. the tests of the workspace, in parallel with `cargo nextest run` plus the doc tests
   (`cargo test --workspace --locked` without cargo-nextest) **[checked]**

`scripts/quick-check.sh` runs the same steps, clippy and the tests only for the packages the change
can affect (changed since the merge base with `origin/main`, and their dependents): run it while
working and before pushing. The full check runs before landing. `cargo deny check` (licences,
advisories, sources) runs when dependencies change. There is no CI for SoulGen.

## 2. Toolchain and formatting

- Rust is pinned in `rust-toolchain.toml` (the same version as Soulshale); edition 2024.
- `rustfmt` with the defaults of `rustfmt.toml`. No manual alignment, no `#[rustfmt::skip]`
  except for tables of numbers, with a comment why.
- Code, comments and documentation are in English.

## 3. Lints

- Every crate has `[lints] workspace = true`; lints are set once in the root `Cargo.toml`,
  never switched off for a whole crate. **[checked]**
- Clippy `pedantic` is on, minus the few lints the root `Cargo.toml` turns off with a reason.
- `#[expect(lint, reason = "...")]`, never `#[allow]`: an expectation that is no longer needed
  warns, and the reason is required. **[checked]** (`allow_attributes`,
  `allow_attributes_without_reason`)
- Every public item has a doc comment. **[checked]** (`missing_docs`)
- Items are as private as possible; `pub(crate)` inside the plugin. **[checked]**
  (`unreachable_pub`)

## 4. No crash points

The generator runs inside the server; a panic or error stops the generation of a whole world.

- No `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!` outside tests. **[checked]**
- Indexing that could be out of range uses `get` / `get_mut` and skips; arithmetic on
  coordinates uses `i32` with known ranges or checked conversions (`try_from`), never a lossy
  `as` cast without an `#[expect]` that proves the range. **[checked]** (pedantic cast lints)
- Building a world may fail (unknown block, invalid configuration): return
  `soulgen_core::Error` with a message a server owner understands. Generating may not fail:
  hooks and density functions return no `Result` and handle every input.

## 5. Unsafe code

- Every crate declares `#![forbid(unsafe_code)]`. **[checked]** (by review of `lib.rs`; the
  plugin's export macro needs none)
- If the plugin ever needs raw ABI calls (an SDK gap not yet closed in Soulshale), they live in
  one module `soulgen-plugin/src/raw.rs` with `#![expect(unsafe_code, reason)]`, each block with
  a `// SAFETY:` comment (**[checked]**: `undocumented_unsafe_blocks`), and are removed when the
  SDK covers them. Values from the other side are read through `soulshale-abi`'s views.

## 6. Errors

- Library errors are enums implementing `Display` and `std::error::Error`; no `anyhow` in
  libraries. Tools may use `anyhow` or `Box<dyn Error>` in `main`.
- Messages say what is wrong and where: `rivers.depth.max: 40 is above 24`,
  `unknown block "minecraft:oak_lgo" in trees.oak.log`.
- Configuration errors are collected, not returned at the first one.

## 7. Hot paths

Hot paths are density functions, hooks and everything they call per position or column.

- **No allocation in steady state.** Scratch buffers live in the per-thread scratch, sized once;
  `Vec::with_capacity` outside the loop, `clear` and reuse inside it. No `String`, `format!`,
  `Box` or `collect` per chunk.
- **No locks**, except the cache maps of `soulgen-core`, held only for the lookup, never while
  computing. No I/O, no logging per chunk (log once per world or per failure).
- **Ids resolved at build time**: blocks and biomes by name once (`Resolver`), stored as
  `BlockId`/`BiomeId` in the module.
- **Loops**: columns outside, Y inside, writing a contiguous slice where possible; no
  `dyn` call per block (one per chunk or per column is fine).
- **Data layout**: plain arrays or struct-of-arrays for per-column data; `f32` for stored
  fields, `f64` for coordinates and noise evaluation.
- `#[inline(always)]` only on small functions measured to matter (noise kernels, index maths).
- No threads of our own (`std::thread::spawn` is forbidden **[checked]**): the server's
  world generation threads call SoulGen; everything shared is immutable and `Send + Sync`.

## 8. Determinism

- Output depends only on seed, effective configuration and position (`ARCHITECTURE.md`,
  section 10).
- No `std::collections::HashMap` / `HashSet` **[checked]** (`disallowed-types`): use
  `rustc_hash::FxHashMap` for lookups and sorted `Vec`s or `BTreeMap` where order is observed.
- Each module draws randomness only from `WorldSeed::derive("<module>")` and coordinate hashes;
  no RNG state carried between chunks or tiles.
- Floats: no `mul_add`; transcendental functions through `libm` in generation code.
- A change that changes generated terrain on purpose updates the golden tests in the same
  commit and says so in the commit message.

## 9. Memory

- No allocation proportional to world size or to the number of generated chunks.
- Every cache has a fixed capacity (from the configuration) and is safe to evict.
- Large tables are built once per world and shared (`Arc`), never per thread.
- New caches state their size per entry and capacity in their doc comment.

## 10. Testing

- Unit tests next to the code (`#[cfg(test)] mod tests`); integration tests in `tests/` of the
  crate. Tests may `unwrap`.
- Every module has at least: a determinism test (same input, same output; independent of call
  order) and a test of its configuration defaults and validation.
- Golden tests for fields: a hash of a fixed area for a fixed seed.
- A fixed bug gets a regression test.
- Tests run in a few seconds each; longer runs (census of a large area) are tools, not tests.

## 11. Benchmarks

- Performance claims are measured with the project's benchmarks before and after, on the same
  machine, and the numbers go into the commit message or report.
- Each crate with hot code has benchmarks (`benches/`) of its hot functions; the chunk rate of a
  pregen run is the end-to-end measure (`ARCHITECTURE.md`, section 9).
- A change that exceeds a budget of section 9 needs a reason and the user's or team's consent.

## 12. Documentation

- Every crate and module starts with `//!` saying what it owns and what it does not.
- Doc comments say what and why, not how in other words; non-obvious invariants are stated
  where they are relied on.
- Configuration options: the doc comment of the field is the user documentation (unit, range,
  default, what it changes visibly).
- Design decisions go into `docs/ARCHITECTURE.md` or `docs/design/`, not into code comments.

## 13. Naming and layout

- Crates `soulgen-<area>`; tools in `tools/<name>`.
- One concern per module; a file grows into a folder (`rivers.rs` → `rivers/`) along a clear
  seam before it reaches 1000 lines. Functions stay under 100 lines **[checked]**
  (`too_many_lines`), at most 6 arguments **[checked]** (a struct otherwise).
- Names say what a thing is in the world (`river_depth`, `coast_distance`), not how it is
  computed (`tmp2`, `val`). Coordinates are `x`, `y`, `z`; chunk coordinates `cx`, `cz`; cells
  `qx`, `qy`, `qz` (4-block quarts).
- Units in names where ambiguous: `_blocks`, `_chunks`, `_cells`.
- Module order inside a file: docs, `use`, constants, public types and functions, private
  helpers, tests.

## 14. Dependencies

- Few and permissive (`deny.toml`: Apache-2.0, MIT, BSD, ISC, Zlib, ...). Each new dependency
  gets a comment in the root `Cargo.toml` saying why, and passes `cargo deny check`.
- Versions are set once in `[workspace.dependencies]`.
- Only `soulgen-plugin` depends on Soulshale (`soulshale-plugin`). It comes from Soulshale's
  `dev` branch until a Soulshale release has the plugin API SoulGen needs; then crates.io
  again. `cargo update -p soulshale-plugin` moves the pin in `Cargo.lock` to the latest `dev`.
  SoulGen never waits for a Soulshale PR to be merged: while one it needs is open, the
  dependency points at a Soulshale branch that merges the open PR branches into `dev`.

## 15. Provenance

- Only code written for SoulGen. No code copied from other projects (also not under permissive
  licences without an entry in a `NOTICE` file), never from GPL-family projects or Mojang.
- No Mojang data in the repository: no copies of `noise_settings`, biome or feature JSON,
  textures or extracted tables. Vanilla keys (`minecraft:oak_log`) are names, not data, and are
  fine.
- Ideas from papers and public descriptions are fine; cite the paper in the doc comment
  (e.g. priority flood: Barnes et al. 2014).

## 16. Commits and changes

- One topic per change; the commit subject says what changes, the body why.
- Changes to Soulshale follow Soulshale's own rules (its `CONTRIBUTING.md`): one PR per topic
  against `dev`, ABI additive only, tested with its quick check.
