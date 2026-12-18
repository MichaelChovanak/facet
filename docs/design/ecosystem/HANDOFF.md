# Living ecosystem: handoff

*Written 2026-12-17 for the coding agents that will build this in facet. It holds everything you need. The design conversation behind it isn't available to you, so this file carries its context. The other files in this folder are the detailed spec. Where this summary and a spec file differ, the spec file wins.*

## The ask, in one paragraph

Michael wants facet worlds that **fill themselves with life**. Start from bare terrain, let water carve it, then let plants colonize it, compete, evolve and split into species, and later animals do the same. The result should be a world as varied as a real forest or jungle, with no hand-placed biomes and no species list. For now **nobody interacts with it**: it is watched, not played. It must run **headless**, deterministic per seed, and it is simulated in **stages on different timescales** (Epochs). Each stage is frozen once it settles, which keeps the whole thing affordable. Evolution is a means to variety, not the point. Once the world is opened, evolution stops and only ecology runs.

How you split the work into tasks, PRs and code structure is your call. Rules, numbers and feel come from these documents.

## How to work from this design

- **Build only from `docs/design/ecosystem/`.** When you hit a question it doesn't answer, use the fallback the spec gives. If it gives none, add the question to [decisions.md](decisions.md) under *Open*, build the simplest version that keeps the question open, and say so in your PR. Architecture, data structures and engine choices are yours. Rules, numbers and feel belong to the design.
- **Numbers are rough starting values** for tuning after playtests. Every number is in [tuning.md](tuning.md) with a range. Load them from a data file the game can reload, never as constants scattered through code. Specs refer to them by name (`shaping_step`).
- **Rules are numbered** so you can cite them in commits and PRs (`ground R11`, `epochs R4`). Capitalized words are defined in [glossary.md](glossary.md).
- **Michael answers feel questions.** Each slice ends with a playtest question that only he answers. Build to the acceptance checks; he judges the feel.
- **Follow `CLAUDE.md`** for repo conventions (module docs, README entries, demo flags, Clippy clean, tests named as sentences, commit and push only when asked).

## Vision

**Hook:** start with bare rock, soil, water and sun, and come back after a few simulated centuries to forests, meadows and jungles no one placed.

**Pillars.** Each one rejects a good idea, and that is what makes it a pillar:

1. **From the ground up.** Every living thing grows only where the Ground lets it: the light, water, soil and warmth at its own spot. *Rejects* placing forests and species by noise patches, the way `trees::Forest` places them today.
2. **Variety is grown, not authored** (reworded for D14). Designers author Forms (how a plant is built: facet's broadleaf, pine and palm growers, plus grass and shrub; later, creature types), Dials (what can vary) and a small starting palette of variants per Form. The Ground sorts them; inheritance, mutation and splitting grow the rest. Never the final species list.
3. **Life needs no one.** The simulation runs headless and deterministic with no player and no renderer. Rendering only reads its state. *Rejects* player intervention for now, and any rule that lives in render code.
4. **Change you can see.** Every heritable Dial shows in form, size or color. *Rejects* hidden stat genes.

**Non-goals for now:** player interaction, fauna before flora works, brains or learned behavior, soil chemistry, continuous growth animation (plants change in Age steps), tectonics.

Full text: [vision.md](vision.md).

## Decisions Michael made (2026-12-17)

| # | Decision | Why it matters to you |
|---|---|---|
| D1 | An **engine layer** any mode can switch on, built first in the sandbox world. It is not part of Dungeon Core or Survivors. | Don't change those games. A new `Gameplay` mode or a flag on the sandbox is your choice |
| D2 | **Species split:** a lineage becomes a new species once its genome drifts past `species_distance` from its parent species and can no longer cross-pollinate with it. It gets a generated name and a stable look | Greening slice, not slice 0 |
| D3 | **Observer only.** The ecosystem must exist and evolve with no intervention first | No player tools, no editing of life |
| D4 | **Must simulate headlessly.** It's fine if evolution is slow, or stops once interaction comes. Evolution serves variety | Headless speed targets are acceptance checks |
| D5 | **Life goes on away from the observer**, coarsely per Region | Present slice |
| D6 | **Water is both** moisture fields and real rivers and lakes carved into the terrain | Slice 0 |
| D7 | **The ground is dynamic:** water flows, soil erodes and is deposited, and plants build soil (a forest floor from generations of litter) | Slice 0 |
| D8 | A **bounded Living map** (2 km square to start), simulated headless. Outside it, today's world | Slice 0 |
| D9 | **Order:** ground and water first, then flora, then fauna | The slice order |
| D10 | Erosion slows to a crawl once life starts, and stops in the Present | Keeps the opened world stable |
| D11 | **Epochs:** simulate in stages on their own timescales, and freeze each one once it settles | The backbone of the whole run |

Claude's provisional calls that Michael hasn't overruled (keep them unless you find a reason not to, and log it): the Ground is simulated on 2 m Columns, not on voxels (C8); the simulation is a plain Rust library with no rendering dependency (C4); trees grow by being re-grown at a new Age with the existing growers (C3); slice 0 is a foundation slice and slice 1 is the fun test (C5). Full list: [decisions.md](decisions.md).

## The shape of the system

### Epochs ([systems/epochs.md](systems/epochs.md))

The World history runs five Epochs in order. Each runs only its own processes at its own Step, ends when it settles, and freezes its results for everything after it:

1. **Landform:** the terrain generator (`Hills`), in one pass.
2. **Shaping:** rain, runoff, rivers, lakes, erosion and deposition, at 10-Year Steps, until mean height change drops below `shaping_settle`. This freezes the terrain, rivers and lakes.
3. **Greening:** plants with evolution, at 1-Year Steps, until the species count settles. This freezes the species list.
4. **Wilding:** animals the same way. This comes later.
5. **Present:** ecology only, at 1-Season Steps. Plants are born, grow, spread and die; soil builds; water rises and falls with the seasons. Nothing evolves and the ground doesn't move. This is the world you open.

Each Epoch's result is saved as a **Snapshot** keyed by the seed plus the tuning of that Epoch and the ones before it, so tuning a later Epoch reuses the earlier ones.

### Ground ([systems/ground.md](systems/ground.md))

- **Columns, not voxels.** The Living map is a 2 m grid of Columns. Each Column is a stack of Layers (Bedrock, Subsoil, Topsoil, Humus, Litter, plus Sand, Gravel and Snow). Each Layer kind has Fertility, Water capacity and Erodibility.
- **Water.** Rain soaks into Columns up to their capacity, and the rest runs downhill. Enough Flow makes a Stream, then a River. Basins fill into Lakes with flat surfaces. Moisture is what plants read.
- **Erosion.** Running water picks up the top Layer and drops sediment where it slows, which makes deltas and silted valley floors. Loose material slumps past `talus_angle`. Plant Cover protects soil.
- **Soil from life.** Litter becomes Humus, and Humus becomes Topsoil, so an old forest has a deep dark floor while a bare ridge stays rock.
- **Light and warmth** come from slope direction, horizon and altitude.

### How it fits facet's code (from reading it on 2026-12-17)

- `field.rs` already stores a density plus a material (`u8`) per 0.25 m voxel sample. So **soil layers are just new materials** (Humus, Litter, Subsoil, Gravel, Mud) and a dig shows the layers. There are well over 200 free material ids. No voxel rework is needed.
- Simulating 0.25 m voxels over 2 km for centuries is too heavy, and facet drops unedited chunks and regenerates them from the seed. So the Columns are the simulation's state, and a new generator (called `Living` in the spec) writes voxels from them. It wraps `Hills` the way `trees::Forest` wraps a generator today, through the `Generator` trait (`generate`, `ground`). `field.rs` stays the single source of truth for what's drawn and collided with; the Columns are what it is generated from.
- A Layer thinner than one voxel can't be geometry. It only sets the surface sample's material, so fresh litter tints the ground.
- Water today is one flat sea plane that follows the player (`spawn_water` and `follow_water` in the demo). **Rivers and lakes need water surfaces at their own heights.** That is new work.
- Chunks whose Columns change need re-meshing, within `remesh_budget` per frame. Headless runs don't mesh.
- There is no world save today (`CLAUDE.md`, Known limits). Snapshots are new.
- `trees.rs` grows a broadleaf from (seed, age), and the `--ages` flag shows it. That is what C3 builds on in the Greening slice.

## Slices

| Slice | Name | Playable goal | Status |
|---|---|---|---|
| 0 | **Ground, Landform and Shaping** | A headless command shapes a seed's Living map and writes PNG maps (height before and after, Flow, rivers and lakes, Moisture, Soil depth, Light, Warmth). In the game, the shaped terrain shows with rivers and lakes, soil Layers appear when you dig, and each field is an overlay | **Ready to build.** Full acceptance checks in [roadmap.md](roadmap.md) |
| 1 | Bare to forest (the fun test) | The Greening starts from a few founder seeds of each Form on the shaped map, runs until settled, and opens as varied meadows, thickets and forests with species that split off along the way | Outlined. Flora and Genome specs are not written yet |
| 2 | Fauna (the Wilding) | Grazers, then predators | Parked |
| 3 | Interaction | The observer becomes a player | Parked |

**Slice 0 acceptance checks** (copied from the roadmap):
- Same seed, same maps, byte for byte.
- After the Shaping on 3 seeds, every River reaches the Sea, a Lake or the map edge without running uphill.
- Valley floors have deeper soil than the ridges above them, and river mouths have deposits.
- Digging a pit in a lowland shows Topsoil over Subsoil over Bedrock in different colors.
- Faked Litter becomes a Humus layer over 50 Years, and faked Cover cuts erosion on a slope by about `cover_protection`.
- The Shaping runs within `shaping_target` (60 s) headless and ends Settled on the default seed.
- A second run with only a Present tuning value changed reuses the Shaping Snapshot.
- In the Present, ground heights don't change over 100 Years, and rivers and lakes stay put.

**Slice 0 playtest question (Michael):** flying over three shaped seeds, do the rivers, lakes and valleys look natural, and can you already picture where forest, meadow and bare rock should be?

## What is not decided yet

- **Flora and Genome specs** (the Greening and the Present's plant life): Forms, Dials and their costs, competition for light and water, seed spread, death and Litter, and disturbance (treefall gaps and fire, proposed as C7). These get written before slice 1. Don't build them in slice 0.
- **Regions and Persistence** for the Present (D5).
- Open questions in [ground.md](systems/ground.md#open) (seasonal rain, groundwater), each with a fallback.
- Ideas Michael raised or approved for later are in [ideas.md](ideas.md) under the parking lot, including tectonics as a future Landform.

## Related background

- The design process this was written with lives in Michael's `ai-research` repo: `notes/game-development/design-process/process.md`.
- Earlier ecosystem research for Dungeon Core (a minimal rule set for a living ecosystem, and balance versus collapse in ecosystem simulators) is in `ai-research`: `notes/zettelkasten/maps/20260408154500-dungeon-core-game-design.md`. It's useful for the Flora and Fauna work, not for slice 0.

## Files

| File | What's in it |
|---|---|
| [AGENTS.md](AGENTS.md) | Index and stage status |
| [vision.md](vision.md) | Seed, pillars, non-goals, loops, degenerate outcomes |
| [systems/epochs.md](systems/epochs.md) | The staged World history |
| [systems/ground.md](systems/ground.md) | Columns, Layers, water, erosion, soil building, light and warmth |
| [systems/AGENTS.md](systems/AGENTS.md) | All systems with status |
| [tuning.md](tuning.md) | Every number |
| [roadmap.md](roadmap.md) | Slices and acceptance checks |
| [decisions.md](decisions.md) | Every decision and provisional call |
| [glossary.md](glossary.md) | Terms |
| [ideas.md](ideas.md) | Idea log and parking lot |
