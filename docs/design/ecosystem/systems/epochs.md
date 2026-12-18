# Epochs

*Michael's idea of 2026-12-17: simulate on different timescales, one after another. Each Epoch runs only its own processes; when it settles, its results are frozen and later Epochs take them as given. Rules are numbered (`epochs R3`). Numbers are tuning names.*

**Owns:** the order of the World history, each Epoch's time step, when an Epoch ends, and what it freezes.
**Serves pillars:** 3 (life needs no one, headless).
**Slice:** 0 (Landform and Shaping), then one Epoch per slice.

## Rules

1. The World history is a fixed sequence of Epochs. Each runs only its own processes, at its own Step:

| # | Epoch | Runs | Step | Ends when | Freezes |
|---|---|---|---|---|---|
| 1 | Landform | The terrain generator (`Hills` today) | none (one pass) | done | Bedrock shape, starting Layers |
| 2 | Shaping | Rain, runoff, erosion, deposition, slumping, Lakes | `shaping_step` (10 Years) | Settled (R3) or `shaping_years_max` | Ground height, Rivers, Lakes, Flow; Moisture's base |
| 3 | Greening | Flora with evolution: spread, competition, Mutation, species splitting; soil building; erosion at `life_erosion_scale` (D10 B) | `greening_step` (1 Year) | Settled (R3) or `greening_years_max` | The species list and each species' Dials |
| 4 | Wilding | Fauna with evolution, on the frozen flora species (later slice) | `wilding_step` | Settled or max | The fauna species list |
| 5 | Present | Ecology only: plants and animals are born, grow, spread, compete and die; soil builds from Litter; water fills and drains by Season. No Mutation, no erosion | 1 Season | Never: this is the world you open | Nothing |

2. A frozen result is read-only to every later Epoch. Later Epochs may still use it (plants read the frozen Moisture base) but never change it.
3. **Settled:** an Epoch ends early when its measure changes by less than its threshold over its last `settle_window` Steps: the Shaping by mean height change (`shaping_settle`, m per century), the Greening and Wilding by the species count and the share of land each covers (`species_settle`).
4. Every Epoch's result is saved as a Snapshot keyed by the seed and the tuning values of that Epoch and the ones before it. A run whose earlier Snapshots match reuses them, so tuning the Greening doesn't redo the Shaping.
5. An Epoch's Step is the only time unit its processes see. Rates in tuning are per Year and scaled by the Step.
6. Within the Present, Seasons step plants and water; the observer can fast-forward (D4). Evolution is off; species never change in the Present.
7. Headless runs stop after any Epoch and write its Snapshot and PNG maps; the game opens from the Present's start (or any later save).

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| epoch | enum | World history | Which Epoch is running |
| step_count | int | Epoch | Steps run so far |
| settle_measure | list of float | Epoch | Last `settle_window` values of its measure |
| snapshots | map from (seed, tuning hash, epoch) to file | World | Reused when they match (R4) |

## Edge cases

- When an Epoch hits its max without settling, then it ends anyway and logs that it did not settle; the next Epoch runs.
- When the Greening ends with fewer than `min_species_target` species, then the run is flagged (a slice 1 acceptance check), not retried automatically.
- When a tuning value of an earlier Epoch changes, then every later Snapshot is stale and rebuilt.
- When the Present needs something frozen to change (a player digs a new channel, later), then that is a question for when interaction starts; until then nothing in the Present can.

## Interactions

- **Ground:** the Shaping runs Ground R5 to R13; the Present runs only R5 to R10 water and R14 soil building, with heights frozen.
- **Flora and Genome:** the Greening runs Mutation and splitting; the Present runs Flora without them.
- **Regions:** in the Present, far Regions step coarse (D5); earlier Epochs run the whole map at the same grain.

## Feel targets

- Tuning one Epoch takes minutes, not hours, because earlier Snapshots are reused.
- The opened world feels stable: rivers stay where they are, species are a known set, while plants still visibly grow, spread and die.

## Open

- Tectonics as a real Landform Epoch instead of `Hills`. Parked: big, and the Shaping already gives natural valleys.
