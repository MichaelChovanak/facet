# Slice roadmap

## Slice 0: the Ground, the Landform and the Shaping

*A foundation slice (C5): everything after rests on it. It answers "does the land, shaped by water, suggest where life should go?"*

- **Playable goal:** For any seed, a headless command runs the Shaping on the Living map and writes top-down maps (height before and after, Flow, rivers and lakes, Moisture, Soil depth, Light, Warmth). In the game, the Living map shows the shaped terrain, with rivers and lakes as water surfaces, soil Layers visible when you dig, and each field as an overlay. A test brush drops Litter to watch Humus build up over Years.
- **Builds:** [Ground](systems/ground.md) R1 to R21 (R15 and R16 with faked Cover and Shade); [Epochs](systems/epochs.md) R1 to R7 for Landform, Shaping and the Present's water (no life yet); the `Living` generator; new materials; river and lake surfaces; overlays, Column inspect and PNG export.
- **Placeholder OK:** overlay colors, flat water surfaces, no plants.
- **Acceptance checks** (2026-12-17, `--living-check` on seeds 7, 11 and 23):
  - [x] Same seed, same maps, byte for byte.
  - [x] After the Shaping on 3 seeds, every River reaches the Sea, a Lake or the map edge, without running uphill.
  - [x] Valley floors have deeper soil than the ridges above them, and river mouths have deposits.
  - [x] Digging a pit in a lowland shows Topsoil over Subsoil over Bedrock in different colors.
  - [ ] Faked Litter becomes a Humus layer over 50 Years (passes); faked Cover cuts erosion on a slope by about `cover_protection` (per Column it does; over a whole covered map one Step's erosion drops 52%, see decisions O1).
  - [ ] The Shaping runs within `shaping_target` headless, and ends Settled on the default seed (Settles after 2000 Years, but takes about 100 s on a 4-core machine; decisions O17).
  - [x] A second run with only a Present tuning value changed reuses the Shaping Snapshot.
  - [x] In the Present, ground heights don't change over 100 Years; rivers and lakes stay put.
- **Tuning exposed:** every Ground name in `tuning.md`.
- **Playtest question (Michael answers):** Flying over three shaped seeds, do the rivers, lakes and valleys look natural, and can you already picture where forest, meadow and bare rock should be?
- **Not in this slice:** plants, groundwater, seasonal rain.

## Slice 1: bare to forest (the fun test)

*Riskiest question: does a variety of plant life emerge on its own, believably, fast enough to simulate centuries headless?*

- **Playable goal:** The Greening starts the shaped Living map bare except for a few founder seeds of each Form at random spots, runs until Settled, and opens in the game: meadows, thickets and forests that differ by slope, height and wetness, with species that split off along the way.
- **Builds:** [Flora](systems/flora.md) R1 to R28 and [Genome](systems/genome.md) R1 to R10 (drafted 2026-12-17, provisional, C11); the Greening Epoch (epochs R1 to R4) and Flora in the Present; trees re-grown by Age step with facet's growers; Regions and Persistence on their fallbacks (decisions O22, O23); the Patch summary for the Wilding.
- **Placeholder OK:** the exact leaf, bark and bloom colours; growers are blocky voxel sculptures, not detailed plants.
- **Acceptance checks** (`--living-check-flora` on seeds 7, 11 and 23):
  - [ ] Same seed, same plants, byte for byte.
  - [ ] At least `min_species_target` Species alive after 300 Years on each seed, and at least `min_born_species` of them born by Mutation (O44).
  - [ ] No Species covers more than half the land.
  - [ ] 300 Years of the Greening run within `headless_target`.
  - [ ] Every Form still has living plants after 300 Years.
  - [ ] The ground sorts the Species: among Tree Species with at least `min_species_pop` members, the wettest-standing and the driest-standing differ in mean water (flora R7) by at least 0.05.
  - [ ] Vines climb: most Vines taller than a creeper stand next to a Tree.
  - [ ] Under woods the soil gains Humus: Columns under a crown for the whole run have more Humus than bare ones.
  - [ ] In the Present, no Species appears or splits over 100 Years, and plants still grow and die.
- **Playtest question:** Flying over it, does it feel like a real, varied forest, and can you tell why each place grew what it did?

## Later slices

- **Slice 2:** grazers, then predators (parked fauna ideas).
- **Slice 3:** interaction: the observer becomes a player (parked).
