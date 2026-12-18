# Systems

| System | Owns | Slice | Status |
|---|---|---|---|
| [Ground](ground.md) | Columns of soil Layers, rain, rivers, lakes, erosion, the Shaping, and the fields plants read (Moisture, Soil, Light, Warmth, Shade) | 0 | Built (slice 0) |
| [Epochs](epochs.md) | The World history as staged timescales (Landform, Shaping, Greening, Wilding, Present), each frozen when it settles; Snapshots | 0 | Landform, Shaping and the Present's water and soil built (slice 0) |
| [Flora](flora.md) | A plant's life: Sprout, Age steps, Spread, competition for Light and water, death, Litter, Cover, Shade; disturbance (C7); the Patch summary | 1 | Drafted 2026-12-17 (C11), provisional; built (slice 1) |
| [Genome](genome.md) | Dials, inheritance with Mutation, mates, Species splitting (D2) and names; plant Dials (animal Dials come with the Wilding) | 1 | Drafted 2026-12-17 (C11), provisional; built (slice 1) |
| Regions | Full simulation near the observer, coarse counts and Dial averages elsewhere (D5) | 1 | On its fallback (O22): the whole map steps at full grain |
| Persistence | What of the living world is saved; pristine areas regenerate from the seed | 1 | On its fallback (O23): a Greening Snapshot |
| [Fauna](fauna.md) | Soil life first: Decomposer Colonies per Column that eat Litter and leave Humus; grazers and hunters later | 1b | Drafted 2026-12-17 for review; picks F1 to F8 provisional |

Facet code this touches: `generate` (a new `Living` generator writes voxels from the Ground's Columns), `palette` (new materials: Humus, Litter, Subsoil, Gravel), the demo's water (rivers and lakes need surfaces at their own heights), `trees` (growers become Forms; placement by noise is replaced inside the living map), `terrain` (re-rasterizing a chunk when a tree steps Age).
