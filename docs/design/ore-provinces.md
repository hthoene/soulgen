# Ore provinces

Ores follow the landscape more like real geology: some regions are richer in some ores, the
rest of the world is poorer in them, and each ore's average over the land stays what `[ores]`
says (Vanilla's, diamonds half of it). Code: `crates/soulgen-world/src/tuning/`. Options:
[`[ores]`](../config-reference.md#ores).

## How

SoulGen keeps Vanilla's ore features (shapes, heights, the badlands' extra gold, emeralds only
in mountain biomes, the ores of ice and dripstone caves) and only changes how often Soulshale's
features step places them, per chunk: each ore's feature rules carry a per-chunk factor
(Soulshale `soulshale.slots` 1.10, regional feature rules). The factor comes from the ore
provinces at the chunk's centre.

```mermaid
flowchart LR
    C[climate inputs at the chunk centre] --> W[province weights 0..1]
    W --> R["raw factor = Π (1 + (boost − 1) · weight)"]
    R --> B["÷ average raw factor over the land of a 40 960-block sample"]
    B --> S["× ore scale ([ores].coal ...)"]
    S --> F[features step: placements × factor]
```

## Provinces

The provinces follow the climate inputs the landforms and biomes grow from, so a province is a
whole landscape (very large, like the biomes), never a patch.

| Province | Where (climate inputs) | Landforms and biomes | Real geology |
|---|---|---|---|
| `mountain_belt` | erosion below −0.375 (levels E0, E1) | mountains, great peaks, plateaus; peaks, slopes, meadows, windswept hills | young orogens: porphyry copper and gold, lapis lazuli in marble, emeralds in pegmatites, cinnabar in volcanic arcs |
| `arid` | temperature above 0.55 (hot) | mesas, canyons; deserts, badlands | arid porphyry copper belts, gold placers and epithermal veins, red beds |
| `shield` | continentalness above 0.3 (far inland) and erosion above 0.05 (flat) | far-inland plains and low hills | old cratons: banded iron formations, kimberlite pipes |
| `basin` | flat, not dry (humidity above −0.1), not far inland | lowland plains, forests, swamps towards the coasts | sedimentary basins: coal measures of swamp forests, bog iron and ironstone |

Edges are soft (smoothstep over about ±0.1 to ±0.15 of each input). Only land counts; at sea
every province weight is 0.

## Default boosts

How much richer a province is than the land outside every province, before the balancing (1:
no change). Where provinces overlap (hot mountains), their boosts multiply.

| Ore | mountain_belt | arid | shield | basin |
|---|---|---|---|---|
| coal | | | | 3.0 |
| copper | 2.0 | 2.5 | | |
| iron | | | 3.0 | 1.3 |
| gold | 2.0 | 2.0 | | |
| redstone | 1.5 | 2.0 | | |
| lapis | 2.5 | | | |
| diamond | | | 2.5 | |
| emerald | 2.5 (cores of the ranges) | | | |

## Wealth stays scarce

- **Balanced per world:** at world creation the raw factors are averaged over the land of a
  128 × 128 sample 320 blocks apart around the origin (emeralds: over the mountain belts, where
  they grow); each ore's factors are divided by that average. Richer provinces therefore mean
  poorer land elsewhere, and the sea floor gets the outside factor (below 1), so the world's
  supply of every ore stays at or below its scale.
- **Diamonds:** scale 0.5 by default; the shields' boost makes them about 0.5 × 2.5 / average
  there (below Vanilla's rate) and rarer than 0.5 elsewhere.
- **Every ore stays findable everywhere:** a factor never reaches 0 (boosts are at least 0.1),
  and every Vanilla biome keeps its ore features, so each block a biome has stays in it.

## Options

- `[ores] provinces = false`: every ore evenly at its scale.
- `[ores] <ore> = <scale>`: world average as a factor of Vanilla's; `0` switches an ore off
  (unobtainable from ore blocks; the defaults never do).
- `[ores.<province>] <ore> = <boost>`: boost per province and ore.
- `[[features.rules]]`: any placed feature or tag, applied last.

## Cost

One climate sample (continents and climate, no landforms) per decorated chunk: about 1.2 µs
(one core, 20 000 chunks), well under a thousandth of a chunk's generation; no memory per chunk.
At world creation 16 384 climate samples for the balance: about 20 ms.
