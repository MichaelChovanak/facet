# Glossary

| Term | Meaning |
|---|---|
| Living map | The bounded area where the ecosystem runs (D8) |
| Column | One 2 m square of the Ground: a stack of Layers with its water ([Ground](systems/ground.md)) |
| Layer | One kind of ground in a Column with a thickness: Bedrock, Subsoil, Topsoil, Humus, Litter, Sand, Gravel, Snow |
| Living | The generator that writes facet's voxels from the Columns |
| Fertility, Water capacity, Erodibility | A Layer kind's properties, in the Layer table |
| Rain | Water falling on each Column each Season |
| Flow | Water running through a Column, a yearly average |
| Stream, River | Columns whose Flow passes `stream_threshold` or `river_threshold` |
| Lake | Pooled water filling a basin to its lowest rim |
| Sea | Water below sea level |
| Moisture | How wet a spot is for plants, 0 to 1 |
| Light | Fraction of full sun a spot gets, before and after Shade |
| Warmth | Yearly average temperature at a spot, °C |
| Litter | Dead plant matter on the ground; becomes Humus, then Topsoil |
| Humus | The dark, rich layer built from Litter |
| Cover | How much plants protect a Column from erosion |
| Shade | How much the canopy above a Column blocks light |
| Epoch | One stage of the World history on its own timescale; frozen when it settles ([Epochs](systems/epochs.md)) |
| Landform, Shaping, Greening, Wilding, Present | The five Epochs: terrain, water and erosion, flora evolution, fauna evolution, ecology only |
| Step | An Epoch's time unit |
| Settled | An Epoch whose measure has stopped changing; it ends and freezes |
| Snapshot | A saved Epoch result, reused when the seed and tuning match |
| Season | The Present's Step; 4 per Year |
| World history | The headless run of every Epoch before the Present, before the world is opened |
| Form | How a kind of plant is built: grass, shrub, broadleaf, pine, palm (from facet's growers) |
| Dial | One heritable value of a Form with a visible effect and a cost |
| Species | Plants that can cross-pollinate; a lineage that drifts past `species_distance` splits off (D2) |
| Region | A patch of the map simulated coarsely when no one is near (D5) |
| Decomposer | The first creature: a tiny brainless slime that lives in the Litter, eats it and leaves Humus ([Fauna](systems/fauna.md)) |
| Colony | The amount of Decomposers in one Column, g per m² |
| Activity | How awake a Colony is, 0 to 1, from its Column's Moisture and Warmth |
