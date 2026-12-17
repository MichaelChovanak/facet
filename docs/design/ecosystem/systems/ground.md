# Ground

*Rules are numbered so specs can cite them (`ground R3`). Capitalized terms are in the [glossary](../glossary.md). Numbers are tuning names from [tuning](../tuning.md). Rewritten 2026-12-17 for D6 (moisture fields and real rivers and lakes) and D7 B (water flows, soil erodes, plants build soil).*

**Owns:** what the land is made of, where its water is, and the conditions every plant reads at its spot.
**Serves pillars:** 1 (from the ground up), 3 (headless).
**Slice:** 0.

## How it fits facet

facet's voxels already hold a material per sample (`field.rs`: density `i8` + `MaterialId` `u8` at 0.25 m), so soil layers are materials in the voxels, with no new data structure there. But the whole Living map at voxel detail is too big to simulate for centuries, and facet only keeps edited chunks. So the Ground is simulated on a coarse **Column** grid (2 m), and a new generator (`Living`, wrapping `Hills` the way `Forest` does) writes each chunk's voxels from the Columns. Chunks still regenerate from the seed plus the saved Columns; player edits stay on top as today.

## Rules

### Columns and layers

1. The Living map (D8 A, `living_map_size`) is a grid of Columns, `cell_size` on a side. A Column is a stack of Layers from the bottom up: Bedrock, Subsoil, Topsoil, Humus, Litter (and Sand, Gravel or Snow where they apply). Each Layer has a thickness in meters. The top of the stack is the ground height.
2. At the start of the World history, each Column is filled from `Hills`: Bedrock up to the terrain height minus a starting soil depth that thins with Slope (`soil_depth_flat`, falling to 0 at `soil_slope_limit`), then Subsoil and Topsoil; beaches start as Sand, peaks above `snow_line` as Snow over Bedrock.
3. Each Layer kind has fixed properties in the Layer table (tuning): Fertility, Water capacity, Erodibility, and its voxel material and color. Humus is the richest and holds the most water; Sand drains and erodes easily; Bedrock doesn't hold water and barely erodes.
4. `Living` writes voxels from the Columns: every sample below the ground height is solid, with the material of the Layer at that depth. A Layer thinner than one voxel shows only as the color of the surface sample (a few centimeters of Litter tints the ground but adds no geometry). Caves from `Hills` are carved after, as today.

### Water

5. **Rain** falls on every Column each Season: `rain_mean` ± `rain_spread` from a smooth noise field, so the map has a wet side and a dry side.
6. Each Season, water infiltrates the Column up to its Layers' Water capacity; the rest runs off. Runoff moves downhill on the Column grid (to lower neighbors, in proportion to the drop) and pools where it can't go lower.
7. **Streams and rivers:** a Column whose yearly Flow passes `stream_threshold` is a Stream; past `river_threshold` a River. Their water surface is drawn; their channels are carved by erosion (R11), not placed.
8. **Lakes:** pooled water that fills a basin up to its lowest rim is a Lake with a flat surface at that level; overflow continues downhill from the rim. Below sea level is Sea.
9. **Moisture** of a Column, from 0 to 1, is its stored water over its capacity, plus a bonus within `shore_range` of a River, Lake or Sea. Plants read Moisture, not raw water.
10. Water evaporates each Season by `evaporation` × Warmth factor, so warm dry sides stay dry.

### Erosion and deposition

11. Running water carries sediment: on each Column the water can pick up `carry_rate` × Flow × Slope × the top Layer's Erodibility, reduced by plant Cover (R15); where the slope eases or the water slows, it drops what exceeds its capacity. Picked-up material comes off the top Layer; dropped sediment adds Topsoil (or Sand and Gravel on beaches and riverbeds).
12. **Slumping:** where the slope between two Columns exceeds `talus_angle` for loose Layers, material slides downhill until it doesn't. Bedrock doesn't slump.
13. **The Shaping** ([Epochs](epochs.md) 2): before any life, water and erosion run alone until the land settles, so valleys, streams, rivers and lakes form on the bare `Hills` terrain. In the Greening, erosion runs at `life_erosion_scale` (D10 B); in the Present, ground heights are frozen and only water and soil building (R14) run.

### Life on the ground

14. **Litter** from Flora (dead leaves, dead plants) adds to the Litter Layer. Each Year, `litter_to_humus` of the Litter becomes Humus, and `humus_to_topsoil` of the Humus becomes Topsoil. Generations of litter build a deep forest floor; bare rock gains soil only where pioneers grow.
15. **Cover:** Flora writes, each Season, how much of each Column its roots and plants cover (0 to 1). Cover reduces erosion (R11) by up to `cover_protection`, so forests hold their soil and bare slopes wash away.
16. **Shade:** Flora writes each plant's crown footprint and density into the Columns under it each Season. Effective Light is base Light × (1 − Shade).

### Light and warmth

17. **Light** (0 to 1) is lower on slopes facing away from the sun (`sun_direction`) and in deep valleys where the horizon is high (8 directions out to `horizon_range`), recomputed when erosion changes the ground height by more than `relight_change`.
18. **Warmth** falls with height by `lapse_rate` from `sea_warmth`, plus `warmth_noise`. It is a yearly average, °C.

### General

19. Every field is readable at any point by bilinear interpolation between Columns.
20. Each Step of the running Epoch updates, in order, water, erosion (if that Epoch runs it), soil and shade. Same seed, same results.
21. Chunks whose Columns changed since they were last meshed are regenerated, at most `remesh_budget` chunks per frame in the game; headless runs don't mesh at all.

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| layers | list of (kind, thickness m) | Column | Bottom to top; top = ground height |
| water | float, m | Column | Stored in the soil this Season |
| surface_water | float, m | Column | Standing or running water above ground |
| flow | float, m³ per Year | Column | Rolling yearly average; decides Stream and River |
| water_kind | none / stream / river / lake / sea | Column | Derived from flow and pooling |
| lake_level | float, m | Lake | Its flat surface height |
| moisture | float 0..1 | Column | Derived (R9) |
| light_base | float 0..1 | Column | Recomputed on large height change |
| warmth | float, °C | Column | Recomputed from height |
| cover | float 0..1 | Column | Written by Flora |
| shade | float 0..1 | Column | Written by Flora |

## Observer input

- Overlays on the terrain for Moisture, Soil depth, Light, Warmth, Flow, Shade, and a cross-section view of one Column's Layers on inspect.
- Headless: a CLI that runs the Shaping (and later the whole World history) and writes top-down PNGs of every field, plus a height map before and after.

## Edge cases

- When erosion would cut below Bedrock, then it stops at Bedrock; Bedrock erodes only at `bedrock_erodibility`, so rivers deepen into gorges very slowly.
- When a River runs into the edge of the Living map, then its water leaves the map; when a basin at the edge would fill, it overflows off the map.
- When a Lake fills a basin that holds a cave mouth, then the cave is ignored for water (no underground water).
- When the player later digs or builds (interaction is not in scope yet), then the edited voxels win over the Columns; how Columns learn of edits is a question for when interaction starts.
- When a Layer thins to under `min_layer`, then it is merged into the Layer below.
- When sediment is dropped into a Lake or Sea, then it raises the bed under the water (deltas form at river mouths).

## Interactions

- **Terrain (`Hills`, a new `Living` generator):** Hills seeds the Columns once; Living writes voxels from them (R4).
- **Flora:** reads Moisture, Soil, Light and Warmth at a plant's spot; writes Litter, Cover and Shade.
- **Water rendering:** rivers and lakes need water surfaces at their own heights; today facet has one sea plane that follows the player.
- **Epochs:** decide which rules run and at what Step (R13, R20).

## Feel targets

- After the Shaping, the map has river valleys that look carved, lakes in basins, deltas, and gentler slopes than raw `Hills`.
- After a few centuries of life, digging into a forest shows a dark Humus layer over Topsoil; digging on a bare ridge hits rock almost at once.

## Open

- Should rain change with the Seasons (a dry summer)? Fallback: no, a steady yearly rain.
- Groundwater (springs, water seeping between Columns underground)? Fallback: no; water moves only on the surface.
