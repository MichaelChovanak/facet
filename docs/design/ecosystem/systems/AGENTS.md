# Systems

| System | Owns | Slice | Status |
|---|---|---|---|
| [Ground](ground.md) | Columns of soil Layers, rain, rivers, lakes, erosion, the Shaping, and the fields plants read (Moisture, Soil, Light, Warmth, Shade) | 0 | Built (slice 0) |
| [Epochs](epochs.md) | The World history as staged timescales (Landform, Shaping, Greening, Wilding, Present), each frozen when it settles; Snapshots | 0 | Landform, Shaping and the Present's water and soil built (slice 0) |
| Flora | A plant's life: Seed, Sprout, Age steps, Spread, competition for light and water, death, Litter; disturbance (C7) | 1 | Scoped |
| Genome | Forms and Dials, inheritance with Mutation, cross-pollination range, species splitting (D2) | 1 | Scoped |
| Regions | Full simulation near the observer, coarse counts and Dial averages elsewhere (D5) | 1 | Scoped |
| Persistence | What of the living world is saved; pristine areas regenerate from the seed | 1 | Scoped |
| [Fauna](fauna.md) | Herds of Grazers and Hunters per Range: eating, drinking, birth, death, the hunt, migration, Camouflage, evolution in the Wilding | 2 | Drafted 2026-12-17 for review; picks F1 to F12 provisional |

Facet code this touches: `generate` (a new `Living` generator writes voxels from the Ground's Columns), `palette` (new materials: Humus, Litter, Subsoil, Gravel), the demo's water (rivers and lakes need surfaces at their own heights), `trees` (growers become Forms; placement by noise is replaced inside the living map), `terrain` (re-rasterizing a chunk when a tree steps Age).
