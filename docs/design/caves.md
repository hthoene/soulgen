# Caves: a world below worth exploring

Status: plan for the user's review (#95). Nothing here is built yet; the work packages of
section 7 become tickets once the user has chosen. The user's words: "An Land ist alles super
cool, aber unterirdisch gibt es glaube noch viel Luft nach oben. Werd da ruhig kreativ" and
"bitte schön umfangreich, plane vorher gut, und mach es richtig spannend und schön in Höhlen".
Direction: the **Fantasy nature** of the surface ([fantasy-nature.md](fantasy-nature.md))
continues below ground. Caves stay natural at heart, every region gets its own underground
character, and rare spectacular caverns wait to be found. Vanilla blocks only, rare and
configurable; the calm preset keeps a natural underground.

Rules this plan keeps (pinned project brief): every Vanilla cave biome (lush caves, dripstone
caves, deep dark, sulfur caves, ice caves) and every block of each stays; every structure
stays intact and reachable (ancient cities, trial chambers, mineshafts, strongholds, geodes,
dungeons), and SoulGen never carves or grows into one (#82); riches do not come easier, and
diamonds stay at most 0.5× Vanilla; no water spills (#65, #66, #78); no perfect shapes (#85);
highlights feel random; fully playable in survival; RAM-light and fast; dimension-aware.

Contents: 1 diagnosis and targets · 2 how caves are generated (architecture, Soulshale API,
costs) · 3 element catalogue · 4 depth layers · 5 configuration and presets · 6 rules every
element follows · 7 work packages · 8 questions for the user.

## 1. Diagnosis: why the underground feels the same everywhere

### What was looked at

- Three areas of 1024 × 1024 blocks, seed `soulgen`, Soulshale at the Cargo.lock pin
  (0.1.0-beta.34, Minecraft 26.4.1), plugin from `main` (2026-12-20):
  - **SoulGen coast**: around the spawn (672, −2240): a forest and plains peninsula, about
    half sea floor;
  - **SoulGen inland**: around 2400, −4200: mountains, plateaus, jungle, savanna, badlands;
  - **Vanilla**: around 0, 0 with Vanilla's generator: savanna, plains, desert, badlands,
    warm ocean.
- A voxel census of the region files (the tool becomes `soulgen-render caves`, package T-C1):
  everything below each column's highest terrain block counts as underground; air, water and
  lava there are cave space. Openness: the shortest air run through a block along X, Y and
  Z (≤ 2 noodle, 3–5 tunnel, 6–11 wide, 12–19 room, ≥ 20 hall). Systems: 6-connected air.
- Cross-sections, plan-view slices and isometric cut-aways (attachments of #95,
  `caves-now-*.png`).

| Measured (each area 1024 × 1024 blocks) | SoulGen coast | SoulGen inland | Vanilla |
|---|---:|---:|---:|
| cave air, share of underground | 6.2 % | 9.7 % | 6.5 % |
| air at 64–96 blocks below ground (the peak) | 9.9 % | 11.3 % | 10.0 % |
| openness: noodle / tunnel / wide / room / hall | 10 / 25 / 30 / 21 / 14 % | 8 / 21 / 24 / 20 / 27 % | 9 / 26 / 27 / 20 / 18 % |
| share of all cave air in the one biggest system | 75 % | 93 % | 80 % |
| isolated pockets under 100 blocks | 4 084 | 7 659 | 4 600 |
| room cores ≥ 20 000 blocks (cheese halls) | 18 | 57 | 39 |
| largest room core, footprint | 216 × 262 | 417 × 294 | 178 × 187 |
| underground water bodies ≥ 1 000 blocks | 163 | 66 | 200 |
| underground lava bodies ≥ 1 000 blocks (the largest at Y −18…−24 or −55) | 51 | 23 | 28 |
| vertical air runs of 40+ blocks per 100 columns | 1.0 | 5.6 | 1.3 |
| 128-block tiles: cave air p10 – median – p90 | 1.7 – 4.2 – 9.8 % | 4.6 – 7.6 – 15.3 % | 3.1 – 5.3 – 9.4 % |
| glow lichen / moss / pointed dripstone per million underground blocks | 111 / 200 / – | 159 / 298 / 433 | 87 / 51 / – |
| diamond ore exposed to cave air, per km² | 350 | 382 | 975 |
| cave biomes below 16 blocks (share of volume) | sulfur 4.2, deep dark 2.6, lush 1.7 % | deep dark 7.7, dripstone 7.0, lush 0.6 % | deep dark 3.0, sulfur 2.5 % |

### Findings

1. **SoulGen's underground is Vanilla's underground.** SoulGen hands Soulshale its terrain
   and climate as density functions; the caves inside come unchanged from Vanilla's noise
   (cheese, spaghetti, noodles, pillars, entrances), its carvers (caves, ravines) and its
   aquifers. Shares, shapes and system sizes match Vanilla to a few percent. On the plan-view
   slices (`caves-now-slices.png`) nobody can tell which half is SoulGen.
2. **No character, no regions.** Every 128-block tile holds the same mix of blobs, worms and
   noodles; the spread between tiles is noise, not landscape. The surface changes from
   jungle to desert to glacier, the rock below does not. Cave biomes are the only variation,
   and they decorate rather than shape (lush caves are 0.6–1.7 % of the volume).
3. **No landmarks.** The biggest spaces are cheese halls: grey blobs 20–60 blocks high with a
   few stone pillars (`caves-now-hall-iso.png`). Nothing a player would tell a friend about:
   no vast cavern, no chasm with a bridge, no underground river, no lake to boat across;
   lava lies only in flat aquifer pools at two levels.
4. **Bare and dark.** Cave walls are plain stone and deepslate with Vanilla's blobs of
   granite, diorite, andesite and tuff; glow lichen comes at about 100 per million
   underground blocks. Light, colour and life exist only in the rare cave
   biomes.
5. **Water without a story.** Underground water is aquifer pools at random local levels; in
   mountains they sit as perched pockets high inside the rock (`caves-now-mountain.png`).
   Nothing flows underground except Vanilla's single-block springs.
6. **Mountains are hollow Swiss cheese.** SoulGen's doubled relief puts much more rock above
   the cave band; Vanilla's noise fills it with the same caves up to the summits (8 % air
   even 192+ blocks below a peak). That rock is the best place for SoulGen's own caverns.
7. **SoulGen's own cave work stops at the surface.** Dripstone grottos and crystal grottos dug
   into slopes, cenotes, waterfall caves behind falls and giant trees' root caves are good
   mouths, but they lead nowhere. The water seal keeps rivers and lakes out of carved caves;
   the cave depth level lets cave biomes reach bedrock.

What already works and stays: Vanilla's caves as the everyday fabric (players know and like
them), all cave biomes, aquifers, ore veins, all structures, the rare diamonds (exposed
diamonds today: 0.36–0.39× Vanilla), SoulGen's grottos, cenotes and waterfall caves.

### Target: the density of wonder below ground

A caver moves 50–150 blocks a minute and sees perhaps 30 blocks ahead, so the rhythm is
denser than on the surface but the big moments are rarer in the area. Distances are
averages only: full jitter, region-varying density, clusters and long quiet stretches.

| Tier | What | Default target |
|---|---|---|
| small sight | a dressed pocket: moss and drip pool, lichen speckles, clay bed, flowstone, roots, a puddle | every 30–60 blocks of passage |
| notable | a room with character: lake room, crystal pocket, waterfall shaft, column room, lava pond, karst gallery junction | every 150–250 blocks of passage |
| highlight | a cavern: great hall, underground lake or river, chasm with bridges, crystal, glow or mushroom cavern, lava lake hall | about every 500 blocks across the map (2–4 per km²) |
| legendary | the underground sea, the abyss, the hollow mountain, the crystal heart, ... | about one per 36 km² (the surface's legendary cell) |

Further targets, measured with the cave census (T-C1):

- **Regions:** the 128-block tiles spread at least three times as wide as today in their
  share of rooms and halls (today p10–p90 0.15–4.3 %): quiet rock below 0.1 %, cavern
  country above 15 %.
- **Volume:** cave air in the world mean 0.9–1.2× Vanilla (ore exposure follows it); a
  province between 0.4× and 2×.
- **Whole ground, chosen mouths** (since #130, in place of the first plan's cave entrance
  within 150–300 blocks almost everywhere, which read as holes everywhere): the land looks
  solid. Caves open to the air on dry land about a third as often as in Vanilla on the same
  areas and break through half as much of the ground; what opens is a mouth, a sinkhole or a
  ravine, not a pockmark, and one lies about 60 blocks away. Every highlight cavern keeps its
  approach from the surface, most of them walkable without a jump (a carved cave may still cut
  one). Measured by the census's "Openings on dry land".
- **Cave biomes:** each of the five has 0.8–1.5× its Vanilla share and forms coherent regions;
  ancient cities stay within ±20 % of Vanilla's count.
- **Riches:** diamond ore exposed to cave air at most 0.5× Vanilla per km²; other ores at most
  1.2× Vanilla.

### How the census counts (since #115)

The numbers of the first census above counted all air below a column's highest terrain block,
so air under overhangs, arches and floating islands passed for cave air, flooded caves for
none, and one area per province gave 1.23× Vanilla where nine other areas of the same
provinces gave 0.64×. The census the targets are measured with now:

- **Cave space is enclosed.** Below the column's highest terrain block, a block of air, water
  or lava is open sky, not cave, when along at least 2 of the 8 horizontal directions a
  straight line through air, water or lava reaches open sky (a block above its own column's
  ground) within 64 blocks. A cave mouth stays cave where only one direction sees out.
- **Cave water counts apart:** cave air, cave water and air + water, each as a share of the
  underground and compared with Vanilla on the same blocks.
- **A fixed, representative set:** `scripts/cave-census.sh` pregenerates the 18 areas of
  512 × 512 blocks of `tools/soulgen-render/data/representative-areas.txt` (A: one per
  province of #100, B: a second one of each, #115) at seed `soulgen` in SoulGen and Vanilla
  and runs `soulgen-render caves --set representative`. Each 128-block tile belongs to the
  province at its centre; tiles pool per province; the world mean weighs each province by
  its share of the land (32 km sampled around the set), so the volume target is read off that
  mean, and the regional spread off the tiles' room and hall air (weighted alike).
- **Flat walls** (since #133): patches of rock exactly in one plane across X or Z facing cave
  air or an open pit, by the largest full rectangle they hold (8 × 10, 12 × 16 and 16 × 24
  blocks), per km², structures left out; the target is as few as Vanilla and none of the
  larger two. Even walls, in two planes side by side, are counted from 16 × 10 blocks on: a
  wall stepping by a single block still looks flat.

## 2. How caves are generated

### The engine today

Vanilla's final density (Soulshale computes it as Vanilla does) decides stone or air per
block:

- near the surface (`sloped_cheese` below 1.5625, about the top 12 blocks):
  `min(sloped_cheese, 5 × entrances)`;
- below: `max(min(cheese + layer, entrances, spaghetti_2d + roughness), pillars)`, where the
  cheese term is written inline in the noise settings and `sloped_cheese` only enters it
  through a small clamp;
- everything interpolated on cells of 4 × 8 × 4 blocks, then `min(…, noodle)` per block;
- the aquifer fills every block below zero density with air, water or lava from its local
  fluid levels (barrier, floodedness, spread and lava noises);
- the carvers (caves, ravines) cut after the noise; Soulshale fuses them with the surface
  rules; then features (lush vegetation, dripstone, sculk, glow lichen, geodes, ores) and
  structures (mineshafts, trial chambers, ancient cities, strongholds) follow.

SoulGen replaces `sloped_cheese` (its terrain) and the climate inputs. It cannot touch the
deep caves today: below the top 12 blocks they ignore `sloped_cheese`, and the named cave
functions can only be **replaced**, not combined with the original. Replacing them would mean
copying Mojang's formulas into SoulGen, which the architecture rules out.

### Five tools

```mermaid
flowchart LR
    P[Cave plan<br/>provinces, cells,<br/>kinds, sites] --> A[A density<br/>wrap entrances, pillars,<br/>noodle, spaghetti]
    P --> Q[A' aquifer<br/>floodedness, barrier, lava]
    P --> B[B surface hook<br/>after the carvers:<br/>materials, water, detail]
    P --> C[C large objects<br/>populate: crystals,<br/>mushrooms, columns]
    P --> D[D feature rules<br/>boosts per province]
    E[E underground climate<br/>biome inputs below<br/>the cave level] --> V[Vanilla cave biomes]
    A & Q --> N[Soulshale noise:<br/>aquifers, beards,<br/>ore veins follow]
```

**A. Density: the big shapes.** With wrapping plugin density functions (Soulshale change A1
below), SoulGen receives the value of a Vanilla cave function and returns its own:
`entrances' = min(entrances, carve)` cuts SoulGen's caverns at every depth (both branches of
the formula use it), `pillars' = max(pillars, fill)` adds rock (columns, bridges, shelves,
and solid ground where a province wants quiet rock), and `noodle`, `spaghetti_2d` and
`entrances` are scaled per province to change Vanilla's mix. Everything Vanilla does after the
density follows by itself: aquifers fill the new space, structure beards keep ancient cities
and trial chambers encased, surface rules, carvers, features and light see real caves. Shapes
are sampled on the 4 × 8 × 4 cells: at least 8–12 blocks thick vertically, 4–6 horizontally;
finer detail is tool B or C.

**The closed ground** (`caves/ground.rs`, `[caves.ground]`). Vanilla's noise caves run on up
to the ground, and its carved caves start at every height up to Y 180, so in SoulGen's
stronger relief they broke through it far more often than in Vanilla (346 against 221
openings per km² of dry land on nine areas; 96 % of them from Vanilla's caves: switched off
alone, the noodles take away 47 %, the carved caves 36 %, the entrances 17 %; SoulGen's
caverns and provinces about nothing). So `entrances`, `spaghetti_2d` and `noodle` close over
an uneven cover of rock below the lowest ground around each column, but for ragged patches of
land where the cover thins out and entrances open as natural mouths; carver rules start the
carved caves deep instead of at any height. The patches are small, so each holds one mouth:
large ones tear whole hillsides open. The mouths widen from 12 blocks below the hole on, so
they lead down. SoulGen's own caverns are carved after the cover and keep their mouths, and
with fewer holes beside them their passages are what leads in: at least 9 blocks wide and 11
high, so none pinches shut between two samples, free of Vanilla's pillars, and on a bed of rock
about 13 blocks thick, uneven and thinner towards its sides, that keeps the caves below from
cutting the floor: a natural bridge where the passage crosses a cave, a ramp where it enters its
hall. The bed gives way to other passages, shafts and water. Over all 21 areas 53 openings per
km² are left (Vanilla 187, before 316), three quarters of them with 30 faces or more, and
0.50 % of the ground is broken (Vanilla 0.94 %, before 1.71 %).

**No plane walls** (since #133). Vanilla's noise caves are shallow: their air is at most about
-0.1 dense. Rock that cuts them with a density of +1 pushes the zero crossing of the host's
interpolation onto the corners of its 4 × 8 × 4 cells, and a cut that starts at once along an
outline (a mouth, a district, the land beside a river) stands upright: together they gave
plane walls of up to 22 × 13 blocks. So everything that closes or opens the host's caves is as
shallow as they are (`CLOSED_SLOPE`, `FILL_STEEPNESS`), joins them by `max` instead of adding
to them, and comes and goes over a slope (`MOUTH_CORE`, `DISTRICT_CORE`). Where the cover has
to end at once, beside a river, that slope runs in bays and spurs (`SLANT`), and the cover's
lower side bends in and out everywhere (`BEND`).
Vanilla's wide tunnels have flat stretches of their own, and an even offset only moves those
walls: so the entrances and the spaghetti get a relief of 16 blocks (`CaveCharacter::uneven`),
under half as strong as their air, and labyrinths get their passages from noodles rather than
from wider spaghetti. Vanilla's canyon carver cuts ravines whose walls stand upright and
straight for dozens of blocks, and a carver knows no relief: so SoulGen switches it off and
carves the same ravines, drawn from the same random numbers, through the cave functions
(`caves/ravines.rs`), with walls that lean, bulge and step back into ledges and gullies
(`caves.ground.ravine_relief`). The census counts what is left under "Flat walls": Vanilla's own
caves, of which SoulGen's high, dry land shows more than Vanilla's.

**A'. Aquifers.** With all router fields as targets (A2), SoulGen sets the aquifer's
floodedness, barrier and lava noises per province and per cavern: drowned galleries in flooded
provinces, dry halls where a cavern must stay dry, lava lakes deep in volcanic provinces, and
no perched pools inside designed caverns.

**B. Surface hook after the carvers: materials, water and detail.** Soulshale already runs
SoulGen's surface hook after its fused surface rules and carvers, so the hook sees the final
caves: it lines walls and floors of planned caverns (calcite, tuff, sandstone, packed ice,
basalt), fills underground lakes and rivers to their own levels and seals them (the
`WaterSeal` pattern), sets small water and lava falls with post-processing marks, and writes
details thinner than a density cell (ledges, lips, rims). It reads blocks only to decide the
block it writes; it needs the structure boxes in the terrain steps (A3) to keep its margin
from structures.

**C. Large objects in populate.** Giant crystals, giant mushrooms, dripstone columns,
hanging gardens and root curtains are large objects (`soulgen_core::object`): a pure function
of seed and plan, each chunk draws the parts reaching into it, structure boxes clip them
(#82). Populate runs after Vanilla's features, so Vanilla's own cave decoration is already
there and SoulGen's objects add to it.

**D. Feature rules.** Vanilla's cave features (glow lichen, dripstone, lush vegetation,
sculk, geodes, springs) are scaled per province through the existing per-chunk feature
factors (`[feature_boosts]`); geodes stay balanced as today.

**E. Underground climate.** The biome table chooses cave biomes from SoulGen's climate inputs
and the depth input (`CaveDepth`). Below the cave level the inputs get their own broad
variation, so lush, dripstone, sulfur and ice caves and the deep dark form large coherent
regions that follow the provinces (lush under humid and flooded land, dripstone under karst,
sulfur under volcanic land, ice under frozen land, deep dark in the deep quiet rock). Above
the cave level nothing changes: the surface biomes stay exactly as they are.

### The cave plan

A new `caves` module (role `CaveKind`, registry like the wonders) is the one place that knows
what lies underground; every tool above queries it.

1. **Provinces**: a warped, jittered cell map of 1.5–3 km regions (ragged outlines, never
   straight borders), each with a character from the surface above (landform, climate,
   distance to the sea, volcanoes) and a seeded share of randomness; their factors blend over
   about 200 blocks.
2. **Cells**: the core wonder grid with 512-block cells for highlights and 6-km cells for
   legendary caverns; a cell holds at most one cavern of a kind fitting its province and
   depth, with random size, depth, orientation and shape seed; no kind twice in neighbouring
   cells.
3. **Underground sites**: caverns keep clear of the candidate chunks of trial chambers and
   ancient cities, computed from the host's `random_spread` placement as `sites` does for
   surface structures (conservatively: whether or not the structure then starts there), of
   strongholds' rings, and of the spawn.
4. **Depth** is counted from the dimension's minimum, sea level and the cave level, never
   from fixed Overworld Y values, so the Nether can follow with its own provinces.
5. **Queries**: `caves_in(area)` fills a caller's `Vec`; columns without caverns answer in a
   few nanoseconds (bounding boxes per lattice column). Tools draw the plan
   (`soulgen-render fields --only caves`).

### Soulshale API improvements

One pull request each against `dev`, additive to the plugin ABI (one minor each), fitting
Soulshale's existing design. SoulGen pins a branch combining `dev` and open PRs while they
wait (note 115); it never works around a missing piece.

| # | Change | What it unblocks |
|---|---|---|
| A1 | **Wrapping plugin density functions**: a plugin density function may ask for the values of the function it replaces; the host samples the original for the same points (it does today anyway) and passes them in (`sample(min, step, count, input, out)`) | carve and fill Vanilla's caves, modulate noodles, spaghetti and entrances per province, without copying Mojang's formulas: provinces, caverns, chasms, legendary caverns |
| A2 | **Every noise router field as target**: the aquifer's `barrier`, `fluid_level_floodedness`, `fluid_level_spread`, `lava`, `exclusion` and the ore vein functions, besides today's climate, depth and `final_density` | flooded provinces, dry halls, lava lakes deep down, no perched pools in caverns |
| A3 | **Structure boxes in the terrain steps**: the hook views of noise, surface and caves get the structure piece boxes as populate has them (PR #43) | block-level carving and dressing that keeps its margin from structures (#82) |
| A4 | **Carver rules**: scale or skip configured carvers per biome and per chunk, like the feature rules | quiet-rock provinces, SoulGen chasms instead of Vanilla ravines where they meet |
| A5 | *(only if needed)* **Structure starts near a chunk** for plugins | caverns that avoid strongholds exactly instead of by prediction |

A1–A3 are needed by the first wave; A4 is should; A5 only if prediction falls short.

### Costs

Budget for everything underground: **at most +0.15 ms per chunk in the world mean**, up to
3 ms in a chunk holding a highlight cavern, and SoulGen as a whole keeps **at least 90 % of
Vanilla's chunk rate with RAM not above Vanilla** (`scripts/bench-pregen.sh`, 8 areas, plus
one cave-heavy area). Where it goes:

- **Density (A, A')**: about 1 225 cell corners per chunk for each wrapped function; columns
  without caverns pass the input through (a copy), caverns evaluate a few warped noises in a
  box. ≈ 0.02–0.05 ms per chunk in the mean.
- **Surface hook (B)**: one pass over the chunk's cave air only in planned caverns and dressed
  provinces, using the column tops the hook already knows. ≈ 0.05 ms mean.
- **Objects (C)**: like the surface wonders, ≈ 0 in the mean, ● in their chunks.
- **Host**: more cave surface means more work for features and light; measured with the
  benchmark, not estimated.
- **RAM**: kilobytes per world (the plan is a pure function of seed and config; no maps),
  per-thread scratch at most 256 KiB, reused.

Cost classes in the catalogue: ○ under 0.05 ms in an affected chunk, ◐ 0.05–0.5 ms,
● 0.5–3 ms.

## 3. Element catalogue

Each element: what and where, rarity (default), Vanilla blocks, how (tool A–E), interplay,
survival and balance, cost, priority (**must** / should / nice), and whether the calm preset
keeps it (*natural*) or turns it off (*fantasy*). Owners by area: **W1** terrain and
hydrology, **W2** climate, biomes, surface, **W3** trees and natural features, **W4**
structures, ores, features, **K** core, **T** tools.

### 3.1 Regional character

**R1 Cave provinces** — must · natural · W2, K
- Each region of 1.5–3 km has one character, drawn by weights from the surface and a seeded
  share of randomness (a karst may lie under a forest, a cavern country under plains):
  - *Labyrinth*: winding passages, many junctions, few halls (spaghetti ×1.5, noodles ×1.3,
    cheese ×0.6); under hills and forests.
  - *Cavern country*: big rooms, few noodles (cheese ×1.5, noodles ×0.5), highlight caverns
    half again as often; under mountains and plateaus.
  - *Karst*: stacked galleries (C4), dripstone everywhere, sinkholes; under karst landforms
    and humid inland.
  - *Drowned*: a regional water table; galleries below it under water, lakes everywhere;
    under swamps, lake districts and low coasts.
  - *Volcanic*: lava lakes deep down, basalt, magma, sulfur caves; under volcanoes and hot
    mountains.
  - *Frozen*: ice caves, frozen lakes and falls; under snowy and frozen land.
  - *Sandstone*: dry, banded sandstone and terracotta walls, sand floors; under deserts and
    badlands.
  - *Quiet rock*: few caves (×0.4), long quiet stretches for mining; about a sixth of the
    land.
- How: A (wrapped noodle, spaghetti, entrances, pillars), A' (floodedness, lava), B
  (materials), D (boosts), E (cave biomes). The provinces' weights keep the world's cave
  volume within 0.9–1.2× Vanilla.
- Interplay: structures unaffected (beards); trial chambers and mineshafts appear in every
  province as in Vanilla.
- Cost: ○. Calm: kept at half strength.

**R2 Coherent cave biomes** — must · natural · W2
- The five cave biomes form large regions aligned with the provinces instead of scattered
  patches; each keeps 0.8–1.5× its Vanilla share; the deep dark keeps its ancient cities.
- How: E. Census (`soulgen-render census` caves and deep columns) before and after; coverage
  check of every cave biome's blocks.
- Cost: ○ (two more noise samples per biome lookup below the cave level).

### 3.2 Cave shapes

**C1 Great halls** — must · natural · W1, K
- Caverns 60–160 blocks across and 25–70 high: a ragged dome, never round, warped by noise;
  floors of terraces, rubble mounds and basins; ceilings with hanging spires. Depth from
  Y −50 to 40, inside mountains up to 40 blocks below the surface. Highlight in every
  province but quiet rock, more often in cavern country.
- Variants: *column hall* (3–9 floor-to-ceiling columns 4–15 thick, waisted, never evenly
  spaced), *bridge hall* (a natural arch crossing at mid-height), *terraced hall* (floor
  stepping down 3–4 levels to a lake).
- Blocks: the province's rock; the cave biome's decoration through features.
- How: A (carve with `min`, columns and bridges with `max`), B (ledges, lips, materials).
- Survival: the floor is reachable on foot from at least two passages; terraces step at most
  6 blocks; no unprotected drop over 20 blocks on the way through. Big dark halls spawn
  mobs: part of caving, lit variants (C16) are rarer.
- Cost: ● in its chunks.

**C2 Chasms** — must · natural · W1
- Rifts 150–500 blocks long, 6–20 wide and 40–90 deep, ragged and winding, crossed by one to
  three natural stone bridges; ledges along one wall at least every 16 blocks of height;
  water or lava at the bottom of some. Rare: about one per 2–3 km², more in mountains and
  karst; a few open to the sky as gorges.
- How: A (carve along a warped curve, bridges with `max`), B (ledges, rims, water seal).
  Where a chasm meets a Vanilla ravine, the ravine yields (A4).
- Survival: a fall is lethal, so the edge is visible (no grass lip hiding it) and a ledge
  route leads down.
- Cost: ● in its chunks.

**C3 Shafts and light shafts** — should · natural · W1
- Vertical pits 20–60 deep linking cave levels, with a spiral of ledges; light shafts from
  the surface into halls (a few blocks wide, ragged), so daylight falls onto a cavern floor.
  Notable.
- How: A, B. Light shafts take the cenote's rules (no water, rims, clearings above).
- Cost: ◐.

**C4 Karst galleries** — should · natural · W1
- In karst provinces: 2–4 stacked levels of horizontal galleries about 20 blocks apart,
  keyhole and tube cross-sections, connected by shafts and collapsed halls; dripstone rich;
  dry upper levels, wet lower levels.
- How: A (stratified tube network from ridged 3D noise on the province's levels), D
  (dripstone, glow lichen).
- Cost: ○–◐ in the province.

**C5 Mountain halls** — should · natural · W1
- Caverns inside high mountains above the valleys, with **windows**: ragged openings in the
  cliff face where the hall meets the outside (light, views, an entrance from a ledge).
  Highlight in mountains.
- How: A; windows only where the cliff faces allow (the terrain's slope); B for ledges.
- Interplay: never under a structure site; cliffs keep their faces (#88).
- Cost: ● in its chunks.

**C6 Walk-in cave mouths** — must · natural · W1, W3
- Big entrances 8–30 blocks wide in hillsides, cliffs and valley sides, ragged arches with a
  sloping floor that leads into a passage system; the gateway of most highlights. About every
  300–500 blocks on hilly land.
- How: A (entrances near the surface), B (floor, rubble, moss); extends the grottos of #44.
- Cost: ◐.

**C7 Sinkholes and dolines** — should · natural · W1
- Collapsed funnels with rubble slopes into an upper cave; open shafts to deeper ones; cenote
  pools where the water table lies near (extends the cenotes). Notables in karst.
- How: landform dip (as cenotes) plus A below; footprints as clearings.
- Cost: ◐.

**C8 Sea caves** — should · natural · W1
- Caves in coastal cliffs at sea level, some passing through a headland as an arch, water at
  the sea's level, gravel beaches inside. Near sea stacks.
- How: A, water from the sea (aquifer at sea level).
- Cost: ◐.

### 3.3 Water and lava

**C9 Underground lakes** — must · natural · W1
- Still lakes 20–80 blocks across on cavern floors, clear and deep, sand, gravel and clay
  shores, sometimes an island or a column standing in the water; glow lichen or cave vines
  above them double in the surface. About every 1–2 km², more in drowned provinces.
- How: A (basin in the cavern floor), A' (aquifer kept out of the cavern), B (water to the
  lake's own level, bed and sides sealed).
- Survival: shores walkable; boats work.
- Cost: ◐.

**C10 Underground rivers** — must · natural · W1
- Rivers in galleries 4–10 blocks wide and 200–800 long, flowing down in steps with small
  waterfalls (1–4 blocks), banks to walk on, pools; they rise at a spring cave and end in a
  lake, a sump or a valley side where they leave as a spring. Variant (nice): a surface
  river in karst sinks into a **ponor** and comes back downstream as a **resurgence**.
  One per 2–4 km² in karst and drowned provinces.
- How: the plan routes them downhill between cells; A carves the gallery, B fills, steps and
  seals the water (the surface river rules: lips, no walls, no curtains); flow marked for
  post-processing.
- Cost: ◐ in its chunks.

**C11 Underground waterfalls** — should · natural · W1
- Narrow falls from a ceiling hole, a higher gallery or a spring in a wall into a pool; never
  a wide curtain, never water on a floor without a pool.
- How: B with post-processing marks.
- Cost: ○.

**C12 Drowned galleries** — should · natural · W1
- In drowned provinces the passages below a regional water table lie under water, with air
  pockets in their roofs, clay and gravel floors, glow lichen at the waterline.
- How: A' (floodedness and spread per province).
- Cost: ○.

**C13 Lava lakes and magma chambers** — must · natural · W4
- Lava lakes 20–100 blocks across deep down (Y −60…−35), in halls with basalt and blackstone
  shores, a crust of obsidian only where water meets them; magma chambers under volcanoes
  linked to the crater's conduit. About one per km² in volcanic provinces, rare elsewhere.
  Variant: a lava fall inside a lava-only chamber (question 4).
- How: A, A' (lava noise), B (rims, materials).
- Rules: never flowing out of its basin, rims at least 2 blocks, nothing that burns within 8
  blocks, never above a passage.
- Cost: ◐.

**C14 Steam grottos** — nice · fantasy · W4
- Warm pools stepping down in calcite sinter terraces underground, magma blocks below, in
  volcanic and geothermal provinces; the underground twin of the hot springs.
- How: B; extends `geothermal`.
- Cost: ◐.

### 3.4 Light, life and stone

**C15 Glow caverns, "the starry ceiling"** — must · fantasy · W4
- Halls whose high ceiling is speckled with glow lichen like a night sky, cave vines with
  glow berries hanging in curtains, sea pickles in the pools: a cavern you can see across.
  Highlight, more in humid and drowned provinces.
- Blocks: glow lichen, cave vines, sea pickles, moss.
- How: B (speckles on ceilings of planned caverns), C (vine curtains), D (lichen boost).
- Balance: light keeps mobs from spawning there; rare enough.
- Cost: ◐.

**C16 Crystal caverns** — must · fantasy · W4
- Caverns lined with amethyst and calcite over smooth basalt, giant crystal spires 5–20
  blocks long leaning out of walls, floors and ceilings, clusters and buds everywhere; under
  mountains and in volcanic provinces. Highlight. Never budding amethyst outside Vanilla
  geodes.
- How: A (cavern), C (crystals; the crystals module), B (lining).
- Cost: ●.

**C17 Giant mushroom caverns** — should · fantasy · W3
- Halls full of red and brown giant mushrooms 10–30 blocks high, mycelium and podzol floors,
  small mushrooms, mushroom stems as bridges; under dark forests, swamps and mushroom fields.
  Highlight.
- How: A, C (the giants' mushrooms), B (floor).
- Cost: ●.

**C18 Lush gardens and hanging gardens** — must · natural · W3
- Bigger lush caves under light shafts and sinkholes: azalea trees growing towards the light,
  moss lawns, big dripleaf over pools, spore blossoms and hanging roots; only lush caves'
  own blocks.
- How: E (lush caves where it is humid), C (azaleas, curtains), D (lush vegetation boost).
- Cost: ◐.

**C19 Dripstone cathedrals** — must · natural · W3
- Dripstone caves with giant columns (dripstone block cores 3–7 thick with pointed dripstone
  tips), curtains along cracks in the ceiling, rimstone pools on the floor.
- How: C (columns), B (pools, sealed), D (dripstone boost), in karst and dripstone caves.
- Cost: ◐.

**C20 Ice caves** — should · natural · W2
- Under frozen land: Vanilla's ice caves biome in coherent regions, walls of packed and blue
  ice in planned caverns, frozen waterfalls as ice columns, frozen lakes.
- How: E, B (materials), C (ice falls).
- Cost: ◐.

**C21 Sandstone and banded caves** — should · natural · W2
- Under deserts and badlands down to about 40 blocks below the ground: walls of sandstone,
  smooth sandstone and terracotta bands (the badlands' colours), sand floors, dry.
- How: B (replaces stone within 3 blocks of cave air in those columns; never ores).
- Cost: ○.

**C22 Volcanic and sulfur caves** — should · natural · W2, W4
- Basalt columns, smooth basalt and tuff walls, magma floors in places, the sulfur caves'
  spikes and pools more often near volcanoes.
- How: E (sulfur caves), B, D.
- Cost: ○.

**C23 Root ceilings** — nice · natural · W3
- Under forests, hanging roots and rooted dirt in the ceilings of upper caves; under giant
  trees their root caves continue into a cave below.
- How: B, C.
- Cost: ○.

**C24 Pocket dressing (small sights)** — must · natural · W3
- In every province but quiet rock: moss patches with drip puddles in basins (one block
  deep, closed on all sides), clay and gravel beds, flowstone streaks of calcite, lichen
  speckles, cobweb corners in dry caves, tufts of pointed dripstone; density per province.
- How: B (one pass over cave floors and ceilings with hashed decisions), D.
- Cost: ◐ (the largest share of the mean cost, measured).

**C25 Deep dark expanses** — must · natural · W2
- The deep dark in large coherent regions with a few wide low halls of sculk; ancient cities
  as in Vanilla, never touched (sites, beards, structure boxes).
- How: E, A.
- Cost: ○.

### 3.5 Legendary caverns

One per legendary cell (about 36 km², the surface's legendary rhythm), chosen by province,
never two of a kind side by side.

- **L1 The underground sea**: a cavern 300–600 blocks across and 60–100 high with a lake you
  cross by boat, islands with columns, a glowing ceiling, waterfalls falling from the roof.
  Drowned or cavern provinces.
- **L2 The abyss**: a ragged shaft from a sinkhole down to a lava lake near bedrock, ledges
  spiralling down, natural bridges across, side caves at every level. Karst or volcanic.
- **L3 The hollow mountain**: a mountain hollowed into one cathedral, windows to the sky in
  its flanks, a lake on the floor, terraces up the walls. Mountains.
- **L4 The crystal heart**: a giant, irregular geode cavern 80–120 blocks across, shells of
  smooth basalt and calcite, amethyst walls and crystals, no budding amethyst. Volcanic or
  mountain.
- **L5 The root cathedral**: below the world tree (the surface legendary) a lush cavern hung
  with roots, azaleas and glow berries. Only where the world tree stands.
- **L6 The frozen cathedral**: an ice cavern under peaks or glaciers with ice columns, frozen
  falls and a blue ice floor. Frozen provinces.

All: A for the shape, then B and C; reachable from the surface on foot; ● in their chunks.

## 4. Depth layers: what a caver finds where

Depths are relative to the dimension (cave level, sea level, minimum Y), so the same table
applies to a later Nether with its own values. Overworld defaults:

| Layer | Overworld | What lives there |
|---|---|---|
| Mouths | surface to 20 below | walk-in mouths, sinkholes, cenotes, sea caves, grottos, light shafts, root ceilings |
| Upper caves | 20 below the surface to Y 0 | karst galleries, underground rivers and lakes, lush gardens, sandstone and ice caves, mountain halls with windows |
| Deep caves | Y 0 to −40 | great halls, chasms, crystal, glow and mushroom caverns, drowned galleries, dripstone cathedrals |
| Abyss | Y −40 to bedrock | lava lakes and magma chambers, deep dark expanses, the bottoms of chasms and the abyss |

## 5. Configuration and presets

- **`[caves]`**: `enabled`, `intensity` (0–2, every cave highlight's frequency at once),
  `volume` (0.5–1.5, the target of cave air against Vanilla; default 1.0), `cell_blocks =
  512`, `legendary_cell_blocks = 6144`, `spawn_clearance_blocks`,
  `structure_clearance_blocks = 24`.
- **`[caves.provinces]`**: `scale_blocks = 2048`, `blend_blocks = 200`, a weight per
  character (`labyrinth`, `caverns`, `karst`, `drowned`, `volcanic`, `frozen`, `sandstone`,
  `quiet`) and `strength` (0–1: how far a province moves away from Vanilla's mix).
- **`[caves.<kind>]`** for each element of section 3 with the wonders' pattern: `enabled`,
  `frequency`, `min_size`, `max_size`, and for some a depth range (`min_y`, `max_y` relative
  to the layers).
- **`[caves.legendary]`** with one entry per legendary kind.
- *Fantasy* elements also follow `[fantasy] enabled` and `intensity`.
- **Presets**:
  - `default`: everything above at the targets of section 1;
  - `calm`: fantasy elements off (glow, crystal and mushroom caverns, steam grottos; the
    crystal heart, root cathedral and underground sea's glowing ceiling), natural highlights
    at about half frequency, provinces at half strength: a natural, regional underground;
  - `vanilla_caves` (option `[caves] enabled = false`): Vanilla's underground as today, for
    servers that want exactly that.
- Worlds pin their configuration as today; new cave elements never cut seams into existing
  worlds.

## 6. Rules every element follows

- **Blocks**: Vanilla blocks only; never as decoration: ore blocks, raw ore blocks, ancient
  debris, budding amethyst (outside Vanilla geodes), gilded blackstone, glowstone,
  froglights, spawners, chests. Ores and their amounts stay `[ores]` and the ore provinces.
- **Cave biomes**: every cave biome keeps all its blocks (coverage check per preset); cave
  materials replace only stone, deepslate and their blobs, never ores, never inside a
  structure box.
- **Structures**: caverns keep `structure_clearance_blocks` from the candidate chunks of
  trial chambers and ancient cities and from strongholds' rings; density shapes leave
  structure beards intact; block-level work keeps the margin from every structure box (A3);
  objects are clipped by the boxes. Mineshafts may bridge a cavern as in Vanilla (they place
  their supports). Dungeons and geodes are features and place where they fit.
- **Riches**: exposed diamond ore at most 0.5× Vanilla per km², other ores at most 1.2×
  (census per package); provinces balance their volume. Exposure compares like with like:
  the share of each ore's blocks with a face to cave air, per terrain class of its column
  (mountains lay more ore bare in Vanilla too). The guard of `[ores.exposed]` turns a share of
  each ore's exposed blocks back into stone or deepslate (#113).
- **Water**: every underground lake and river has a closed bed and sides; falls are narrow
  columns into pools; no water reaches a cave below through a gap; no water sheets; the
  surface water stays sealed from every new cave (`WaterSeal` extended to SoulGen's
  caverns).
- **Lava**: deep or volcanic only, contained, rims of 2 or more, 8 blocks from anything that
  burns, never over a passage.
- **Survival**: main routes through a cavern have no unprotected drop over 20 blocks; chasms
  and the abyss show their edges and offer ledge routes; every highlight is reachable on
  foot.
- **Shapes**: no round domes, discs, rings, straight walls, flat ceilings or even spacing;
  every outline is warped and ragged (#85).
- **Rhythm**: positions jittered, density varying by region, clusters and quiet stretches;
  kinds and sizes random within their ranges.
- **Dimensions**: depths, levels and materials come from the dimension's values and the
  province table; nothing hard-codes Overworld Y.

## 7. Work packages

One package per ticket; each lands on its own, measures its cost (`scripts/bench-pregen.sh`)
and its effect (cave census), and shows pictures on its ticket: a cross-section, a plan-view
slice and an iso cut-away of each new element, before and after.

| # | Package | Owner | Depends on | Elements |
|---|---|---|---|---|
| K-C1 | **Soulshale cave API and plumbing**: PRs A1–A4 against `dev`; SoulGen's wrapped density roles (carve, fill, modulate), aquifer roles, structure boxes in the terrain hooks; combined pin branch while the PRs are open | kern | – | all |
| K-C2 | **Cave plan core**: `caves` module, `CaveKind` role and registry, cells on the wonder grid, underground sites, depth layers per dimension, `[caves]` sections, calm preset, `fields --only caves` | kern | – | sections 2, 5, 6 |
| T-C1 | **Cave census and pictures**: `soulgen-render caves <world>` (every metric of section 1, ore exposure, drops, systems, tiles, cave biomes), `--slice Y` plan views, a caver's walk census (what one meets per 100 blocks of passage), a cave-heavy area in the benchmark | tools-betrieb | – | section 1 targets |
| W2-C1 | **Cave character**: provinces (R1) with Vanilla cave modulation and the volume balance, underground climate (R2) with the census of all five cave biomes and ancient cities, cave materials (sandstone, banded, ice, volcanic) | worldgen-2 | K-C2; K-C1 for the modulation | R1, R2, C20–C22, C25 |
| W1-C1 | **Great caverns**: great halls with columns, bridges and terraces, chasms, shafts and light shafts, karst galleries, mountain halls with windows, walk-in mouths, sinkholes, sea caves | worldgen-1 | K-C1, K-C2 | C1–C8 |
| W1-C2 | **Underground water**: lakes, rivers with falls, waterfalls, drowned galleries, ponors and resurgences, the seal of all of it | worldgen-1 (or the first free member) | K-C1, K-C2; W1-C1 for lakes in halls | C9–C12 |
| W3-C1 | **Cave life**: giant mushroom caverns, lush and hanging gardens, dripstone cathedrals, root ceilings, pocket dressing everywhere | worldgen-3 | K-C2; W1-C1 for the caverns | C17–C19, C23, C24 |
| W4-C1 | **Crystals, glow, lava and balance**: crystal caverns, glow caverns, lava lakes and magma chambers, steam grottos, underground feature boosts, ore exposure and diamond guard, structure safety census underground | worldgen-4 | K-C2; W1-C1 for the caverns | C13–C16, C22, section 6 |
| L-C1 | **Legendary caverns**: underground sea, abyss, hollow mountain, crystal heart, root cathedral, frozen cathedral | worldgen-1 with worldgen-3 and worldgen-4 | W1-C1, W1-C2, W3-C1, W4-C1 | L1–L6 |
| P-C1 | **Presets with the user**: tune `default` and `calm` from renders, a test-server walk and the cave census | manager + all | the packages above | section 5 |

Acceptance checks, in every package where they apply:

- **K-C1**: Soulshale's tests for each PR (a wrapping function that returns its input gives
  Vanilla's terrain block for block; aquifer targets; boxes in terrain hooks); SoulGen's
  world unchanged block for block while the wrapped roles pass through; cost of a pass-through
  below 0.02 ms per chunk.
- **K-C2**: the plan is a pure function (golden tests); a 32 × 32 km map of provinces and
  cells shows jitter, clusters and gaps; no cavern within the clearance of a trial chamber or
  ancient city candidate; `calm` and `vanilla_caves` load.
- **T-C1**: the census reproduces section 1's table on the same worlds; the walk census gives
  the rhythm of section 1 per tier.
- **W2-C1**: tile spread of rooms and halls at least three times today's; cave volume
  0.9–1.2× Vanilla; each cave biome 0.8–1.5× Vanilla, coverage check passes for all five;
  ancient cities ±20 %; surface biomes unchanged (biome census above the cave level equal).
- **W1-C1**: 2–4 highlight caverns per km² across the provinces; every one reachable on foot
  from the surface (route search in the census); no unprotected drop over 20 blocks on main
  routes; structure boxes untouched; cost within budget.
- **W1-C2**: no water block next to air below its level anywhere (spill scan over the
  pregenerated area), no water sheets; lakes and rivers at the target rhythm.
- **W3-C1**, **W4-C1**: only allowed blocks (block census), objects clipped by structures,
  exposed diamonds ≤ 0.5× Vanilla, other ores ≤ 1.2×; lava 8 blocks from flammables.
- **L-C1**: each kind once in a test world at a chosen seed, reachable, within budget.
- **Every package**: `scripts/quick-check.sh`; bench-pregen before and after (SoulGen ≥ 90 %
  of Vanilla's chunk rate, RSS not above Vanilla).

Order: K-C2 lands first (small), then K-C1; T-C1 and W2-C1 start at once; W1-C1, W3-C1 and
W4-C1 start on the plan core and build their shapes headless (tests, `fields` maps) while
A1–A3 are in review, wired through the combined pin branch.

```mermaid
flowchart LR
    KC2[K-C2 cave plan core] --> W2C1[W2-C1 cave character] & W1C1[W1-C1 great caverns] & W3C1[W3-C1 cave life] & W4C1[W4-C1 crystals, glow, lava, balance]
    KC1[K-C1 Soulshale cave API] --> W2C1 & W1C1 & W1C2[W1-C2 underground water]
    W1C1 --> W1C2 & W3C1 & W4C1
    W1C1 & W1C2 & W3C1 & W4C1 --> LC1[L-C1 legendary caverns]
    TC1[T-C1 cave census] -.measures.-> W2C1 & W1C1 & W1C2 & W3C1 & W4C1
    W2C1 & LC1 --> PC1[P-C1 presets with the user]
```

## 8. Questions for the user

1. **Rhythm**: a highlight cavern about every 500 blocks across the map, something notable
   every 150–250 blocks of passage, a legendary cavern per 36 km²: right, or more or fewer?
2. **Fantasy below ground**: glow caverns with a starry ceiling, crystal caverns, giant
   mushroom caverns and the underground sea in the default; the calm preset without them?
3. **Danger**: chasms and the abyss with real, deadly drops (visible edges, ledge routes,
   bridges), but no hidden drops in halls: right?
4. **Lava**: lava lakes deep down and in volcanic regions; also rare lava falls inside closed
   lava chambers, or no flowing lava at all?
5. **Cave volume**: about as much cave space as Vanilla, regrouped into fewer but grander
   spaces with quiet regions between, or noticeably more (ores become easier to find)?
6. **Rivers disappearing into the ground** (ponors) and coming back as springs: wanted?
7. **Light**: glowing caverns keep mobs away where they are: fine?
