# Decisions

## Open

*Raised while building slice 0 (2026-12-17). Each is built with its fallback, which keeps the question open: change the answer here and in `assets/ecosystem/tuning.ron` (names marked provisional), not in code. The two questions already in [Ground](systems/ground.md#open) (seasonal rain, groundwater) run on their fallbacks too.*

| # | Question | Options | Pick | Fallback | Blocks |
|---|---|---|---|---|---|
| O1 | How does running water erode? R11 names a pick-up and a capacity but not how they combine | Transport-limited (capacity caps the load); detachment-limited (pick-up regardless of load) | | Capacity = `carry_rate` × Flow × Slope; below it, water picks up the shortfall × the top Layer's Erodibility × (1 − Cover × `cover_protection`), Layer by Layer; above it, it drops the excess. So Cover cuts erosion by `cover_protection` on any Column the water reaches clean, but on a long slope water that picked up less upstream has capacity left lower down, and a fully covered slope loses more than 10% of a bare one | Feel of slice 1 (how much forests hold their soil) |
| O2 | Snow is a Layer (R1, R2) but not in the Layer table | Add it to the table | | Fertility 0, capacity 0, erodibility 0.02 (like Bedrock was) | Nothing yet |
| O3 | How the starting soil (R2) splits between Subsoil and Topsoil | A share; a fixed Topsoil depth | | `topsoil_share` 0.5 of it is Topsoil | Nothing |
| O4 | How deep must pooled water be to count as a Lake? Without a floor, every 1 cm dip is one | A depth; an area | | `lake_min_depth` 0.25 m (one voxel; shallower can't be drawn) | Nothing |
| O5 | How Light (R17) combines slope, sun and horizon | | | `light_direct_share` 0.5 of it is direct sun (the cosine to `sun_direction`, none if the horizon toward the sun is higher), the rest open sky (8 directions to `horizon_range`); north is -Z, so the sun is toward +Z | Flora's light competition (slice 1) |
| O6 | How wide `warmth_noise`'s variety is | | | `warmth_noise_scale` 256 m features | Nothing |
| O7 | How deep a Stream's or River's drawn water is (R7 says its surface is drawn) | From Flow; fixed | | `river_depth` 0.4 m above the bed | Nothing |
| O8 | How the Living map meets today's world at its edge (D8) | A cliff; a blend | | The shaped ground blends smoothly back into `Hills` over `edge_blend` 64 m inside the edge | Nothing |
| O9 | Is "in proportion to the drop" (R6) also how a River runs? It spreads water so much that no River forms | Proportional everywhere; channels keep their water | | Below `stream_threshold`, proportional to the drop; a Stream or River sends all its water down its steepest drop | Nothing |
| O10 | Does runoff soak into the Columns it runs onto (R6)? | Yes; only rain soaks in | | Yes: arriving water tops a Column up to capacity before running on, so valleys are wetter | Nothing |
| O11 | What "`evaporation` × Warmth factor" (R10) and the shore bonus (R9) are | | | Warmth factor = Warmth / 15 °C (none below 0 °C). Moisture near water rises linearly to 1 at the water's edge from 0 at `shore_range` | Nothing |
| O12 | Which basins hold Lakes (R8)? A dry basin may never fill | Water balance per basin; every basin | | Every basin fills to its rim | Nothing |
| O13 | What "Settled" measures for the Shaping (epochs R3): sediment that settles and lifts again never stops moving | Per-Step change; net change | | Net: mean height change over each `settle_window` Steps, per century | Nothing |
| O14 | What sediment becomes where it drops (R11: "Topsoil, or Sand and Gravel on beaches and riverbeds") | | | Sand under the Sea, Gravel in a River's bed, Topsoil elsewhere (Lakes included) | Nothing |
| O15 | Where sea level is | Hills' 0 m; the game's sea plane | | The game's sea plane, 1.2 m: below it is Sea, connected or not | Nothing |
| O16 | `min_layer` merges thin Layers into the one below; does that apply to fresh Litter on top? | All Layers; all but the top | | All Layers (Ground edge cases): Litter under 2 cm merges into what's below it | Litter in slice 1 |
| O17 | The Shaping takes about 100 s on the 2 km map on a 4-core machine, against `shaping_target` 60 s | Faster code; `shaping_step` 20; a smaller map | | Left as is: it runs once per seed and tuning (Snapshots) | Slice 0 check |
| O18 | Can caves form naturally, as the Ground evolves, now that the noise caves are gone (D12)? | Dissolution caves: water soaking down through a soluble Bedrock kind (limestone) widens cracks into passages over the Shaping, and a Lake or River that drains into one leaves a sinkhole; sea caves: waves cut the foot of coastal cliffs; lava tubes from a volcanic Landform; none | | None: the Ground is solid to its Bedrock. Needs a 3D Bedrock store (the Columns are 2D) and groundwater, still open in Ground; worth a slice of its own after flora | Nothing yet |
| O32 | What keeps a Stream or River one continuous cut? Erosion and slumping leave low dams across channels (a slumped bank, a gravel bar), and on 2026-12-17 36% of channel Columns on seed 7 lay in pits about 0.9 m deep, which read as a row of holes. A diagonal step also left a dimple between two banks | Cut through the dams; fill the pits with sediment; leave them (they are Lakes) | | After every Step, each pooled channel Column is cut out along the way its water leaves, by up to `carve_depth` 2 m at `carve_grade` 0.01 m per Column (a higher dam stays a Lake); a diagonal step lowers the lower bank to halfway down it. The cut material is carried off. Fewer Lakes result: on seed 7, 3600 Lake Columns instead of 13 300 | Nothing |

## Fauna questions for Michael

*Raised 2026-12-17 while reworking [Fauna](systems/fauna.md) around one basic Decomposer, on Michael's steer (start with a brainless keystone creature, like springtails eating leaf litter). Answer by letter; until then the spec is written on Claude's pick. F1 and F4 are decided (D13). The herd-and-hunter draft that came before is parked in [ideas](ideas.md#parking-lot).*

| # | Question | Options | Pick | Why the pick |
|---|---|---|---|---|
| F2 | Does it evolve yet? | A: one species, no Dials. B: Dials now (dryness and cold tolerance, shown as colour), splitting by the Genome | A | Prove the keystone loop first; Dials are the next step |
| F3 | When is it built? | A: now, as slice 1b on slice 0's map, fed by the test Litter brush and a seed key, then hooked to Flora's Litter. B: after flora is built | A | Its only input is Litter, which slice 0 already has; it can't block flora |
| F5 | Do they eat Carcasses? | A: later, when something dies that leaves one. B: now | A | Nothing leaves a Carcass yet |
| F6 | Does fire kill them? | A: no, it only burns their food. B: yes | A | They live in the soil |
| F7 | What comes after them? | A: decide after Michael watches slice 1b; candidates are a brainless creature that eats Decomposers, or one that eats live plants. B: go back to the herd draft | A | Michael's order: work up from the simplest |
| F8 | Individuals or a field? | A: a Colony amount per Column, drawn as slimes near the observer. B: individual creatures | A | Millions of tiny creatures over centuries need a field; individuals are only drawn |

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
| C9 | The living world is its own `Gameplay::Living` mode (`--living`), with no Core, raids or waves (D1) | It's watched, not played (D3), and the Dungeon Core and Survivors games stay untouched |
| C10 | Every Epoch can be looked at on its own: `--living-shape` writes each Epoch's field maps, a Shaping timelapse and a report into one HTML page; `--living-epoch` opens the game on the Landform's or the Shaping's result | Michael asked (2026-12-17) to judge each Epoch's quality and see which needs work |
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
| D13 | There are no bacteria in this world: slimes are the native detritivore and the keystone species. Litter barely rots without them (fauna R12, so F1 and F4 are settled: a tiny slime, and decay is theirs) | 2026-12-17 | Michael | Start fauna with one basic creature that holds the ecosystem up, then work up |
| D14 | Variety is a hybrid: types (Forms) and a small starting palette of variants per type are authored; the Ground sorts them, and evolution adds variants and new species on top (life plan L9, option D) | 2026-12-17 | Michael | Variety from Year 0 without waiting on slow tree generations; each seed still grows its own species |
| D12 | No noise caves: `Hills` is solid to the bottom, in every game (Dungeon Core, Living); Survivors' valley never had any | 2026-12-17 | Michael | The worm tunnels looked random and the Ground's water and erosion never saw them. Caves may come back from the simulation (O18) |
