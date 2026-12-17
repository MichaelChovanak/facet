# Slice roadmap

## Slice 0: the Ground, the Landform and the Shaping

*A foundation slice (C5): everything after rests on it. It answers "does the land, shaped by water, suggest where life should go?"*

- **Playable goal:** For any seed, a headless command runs the Shaping on the Living map and writes top-down maps (height before and after, Flow, rivers and lakes, Moisture, Soil depth, Light, Warmth). In the game, the Living map shows the shaped terrain, with rivers and lakes as water surfaces, soil Layers visible when you dig, and each field as an overlay. A test brush drops Litter to watch Humus build up over Years.
- **Builds:** [Ground](systems/ground.md) R1 to R21 (R15 and R16 with faked Cover and Shade); [Epochs](systems/epochs.md) R1 to R7 for Landform, Shaping and the Present's water (no life yet); the `Living` generator; new materials; river and lake surfaces; overlays, Column inspect and PNG export.
- **Placeholder OK:** overlay colors, flat water surfaces, no plants.
- **Acceptance checks:**
  - [ ] Same seed, same maps, byte for byte.
  - [ ] After the Shaping on 3 seeds, every River reaches the Sea, a Lake or the map edge, without running uphill.
  - [ ] Valley floors have deeper soil than the ridges above them, and river mouths have deposits.
  - [ ] Digging a pit in a lowland shows Topsoil over Subsoil over Bedrock in different colors.
  - [ ] Faked Litter becomes a Humus layer over 50 Years; faked Cover cuts erosion on a slope by about `cover_protection`.
  - [ ] The Shaping runs within `shaping_target` headless, and ends Settled on the default seed.
  - [ ] A second run with only a Present tuning value changed reuses the Shaping Snapshot.
  - [ ] In the Present, ground heights don't change over 100 Years; rivers and lakes stay put.
- **Tuning exposed:** every Ground name in `tuning.md`.
- **Playtest question (Michael answers):** Flying over three shaped seeds, do the rivers, lakes and valleys look natural, and can you already picture where forest, meadow and bare rock should be?
- **Not in this slice:** plants, groundwater, seasonal rain.

## Slice 1: bare to forest (the fun test)

*Riskiest question: does a variety of plant life emerge on its own, believably, fast enough to simulate centuries headless?*

- **Playable goal:** The Greening starts the shaped Living map bare except for a few founder seeds of each Form at random spots, runs until Settled, and opens in the game: meadows, thickets and forests that differ by slope, height and wetness, with species that split off along the way.
- **Builds (outline):** Flora, Genome, Regions, Persistence, disturbance (C7); trees re-grown by Age step with facet's growers.
- **Acceptance checks (outline):** at least `min_species_target` species alive after 300 Years on 3 seeds; no species covers more than half the land; the run meets `headless_target`.
- **Playtest question:** Flying over it, does it feel like a real, varied forest, and can you tell why each place grew what it did?

## Later slices

- **Slice 2:** grazers, then predators (parked fauna ideas).
- **Slice 3:** interaction: the observer becomes a player (parked).
