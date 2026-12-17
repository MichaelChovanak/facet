# Decisions

## Open

*None open for slice 0.*

| # | Question | Options | Pick | Fallback | Blocks |
|---|---|---|---|---|---|

## Provisional calls by Claude

| # | Call | Why |
|---|---|---|
| C1 | The design lives in `docs/design/ecosystem/`, beside the Dungeon Core `docs/design.md` | Keeps the existing game's design untouched |
| C2 | Genomes are a few named Dials per Form, each with a visible effect and a cost | Pillars 2 and 4; cheap enough for millions of plants |
| C3 | Trees grow by being re-grown at a new Age with the existing growers, a few steps per life | `trees.rs` already grows a tree from (seed, age); stepwise regrowth keeps re-rasterizing chunks rare |
| C8 | The Ground is simulated on 2 m Columns of Layers, and a new `Living` generator writes facet's voxels from them; the voxel field itself is not reworked | facet already stores a material per voxel; simulating 0.25 m voxels over 2 km for centuries is too heavy |
| C4 | The simulation is a plain Rust library with no Bevy rendering dependency; the game reads its state | Pillar 3, and it lets `cargo test` and a CLI run centuries |
| C5 | Slice 0 is Ground alone, even though the process says slice 0 is the fun test | Michael asked to start from the earth and water; slice 1 is the fun test. A lesson for the process: a foundation slice can come first when everything rests on it |
| C6 | A World history is simulated before the world is opened; once open, time may run slower or pause (D4) | Michael's D4 answer |
| C7 | Slice 1 includes two disturbances: treefall gaps (a big tree dies and leaves light) and fire in dry places | Real forests stay varied because of gaps; without them succession ends in one species |

## Decided

| # | Decision | Date | By | Why |
|---|---|---|---|---|
| D1 | An engine layer any mode can switch on, built first in the sandbox world | 2026-12-17 | Michael | |
| D3 | Observer only for now; the ecosystem must exist and evolve without intervention first | 2026-12-17 | Michael | |
| D4 | Must simulate headlessly; slow or stopped evolution once interaction starts is fine; evolution serves variety | 2026-12-17 | Michael | |
| D5 | Life goes on away from the observer, coarsely per Region | 2026-12-17 | Michael | |
| D2 | A lineage becomes a new species once its genome drifts past `species_distance` from its parent species and it can no longer cross-pollinate with it; it gets a generated name and a stable look | 2026-12-17 | Michael | |
| D6 | Water is both: moisture fields over the terrain, and real rivers and lakes carved into it | 2026-12-17 | Michael | |
| D7 | The Ground is dynamic: water flows, soil erodes and is deposited, and plants build soil | 2026-12-17 | Michael | |
| D8 | A bounded Living map (2 km square to start), simulated headless | 2026-12-17 | Michael | |
| D10 | Erosion slows to a crawl once life starts (Greening) and stops in the Present | 2026-12-17 | Michael | |
| D11 | Simulate in Epochs on their own timescales; each settled Epoch is frozen and taken as given by the next | 2026-12-17 | Michael | Performance, and tuning one stage without redoing earlier ones |
| D9 | Order: Ground first, then flora, then more complex life | 2026-12-17 | Michael | His note with the answers |
