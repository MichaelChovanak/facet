# Ideas log

## Untriaged

| Date | Idea | Source | Tag |
|---|---|---|---|

## Triaged 2026-12-17 (second pass, after Michael's answers)

| Idea | Source | Outcome | Where |
|---|---|---|---|
| Flora and fauna that grow and evolve to create an ecosystem full of life | Michael | Merged: the seed | [Vision › Seed](vision.md#seed) |
| Observer only for now: the ecosystem should exist and evolve without intervention first | Michael (D3) | Merged: pillar 3; player interaction moved to the parking lot | [Vision › Pillars](vision.md#pillars) |
| Simulate it headlessly; evolution may be slow or stop once we interact | Michael (D4) | Merged: pillar 3, and the World history idea (simulate centuries before you arrive) | [Vision › Loops](vision.md#loops) |
| Evolution is a means to variety, like a real forest or jungle | Michael (D4) | Merged: pillar 2, and the goal of slice 1 | [Vision › Pillars](vision.md#pillars) |
| New species branching off (D2), leaning B | Michael | Provisional: a species splits by genome distance; still open for discussion | [Decisions D2](decisions.md#open) |
| Start with just the flora, then work up to more complex life | Michael | Merged: the slice order | [Roadmap](roadmap.md) |
| Start with how we define the earth and water that life grows on | Michael | Merged: slice 0 is Ground | [Ground](systems/ground.md) |
| The player as the selection pressure (hunt the slow wolves...) | Claude | Rejected for now by pillar 3; parked | Parking lot |
| Camouflage as the first evolving trait | Claude | Parked with fauna | Parking lot |
| Trees grow for real, using the broadleaf grower's age parameter | Claude, from `trees.rs` | Merged | [Systems › Flora](systems/AGENTS.md) |
| Life goes on where you aren't, coarsely per region | Claude, confirmed by Michael (D5) | Merged | [Systems › Regions](systems/AGENTS.md) |
| Ground fields derived from the terrain generator's height, like the trees already use `Generator::ground` | Claude | Merged | [Ground R1](systems/ground.md#rules) |
| Disturbance (treefall gaps, fire in dry places) keeps a forest varied | Claude | Open: proposed for slice 1 | [Decisions C7](decisions.md#provisional-calls-by-claude) |

## Triaged 2026-12-17 (third pass)

| Idea | Source | Outcome | Where |
|---|---|---|---|
| Water as both moisture fields and real rivers and lakes | Michael (D6) | Merged | [Ground R5 to R10](systems/ground.md#water) |
| Dynamic ground: water flows, soil erodes, plants build soil | Michael (D7) | Merged, with the Shaping before life | [Ground R11 to R15](systems/ground.md#erosion-and-deposition) |
| Different soil properties, a forest floor from generations of leaf litter | Michael | Merged: Layers per Column, Litter to Humus to Topsoil | [Ground R1 to R4, R14](systems/ground.md#columns-and-layers) |

## Triaged 2026-12-17 (fourth pass)

| Idea | Source | Outcome | Where |
|---|---|---|---|
| Simulate on different timescales: geology first, then water and erosion, then life; freeze each stage once settled ("out of timescale") | Michael | Merged: the Epochs system | [Epochs](systems/epochs.md) |
| Stop tree and most creature evolution once a variety exists | Michael | Merged: the Present has no evolution | [Epochs R6](systems/epochs.md#rules) |
| Continuous tectonic plates | Michael | Parked: the Landform Epoch uses `Hills` for now | Parking lot |

## Triaged 2026-12-17 (fauna)

| Idea | Source | Outcome | Where |
|---|---|---|---|
| Herds of grazers and hunters per Range, Camouflage as the first trait | Claude's first fauna draft | Parked by Michael: start smaller and work up | Parking lot |
| Start fauna with one basic, brainless keystone creature, like springtails eating leaf litter, nematodes, or slimes | Michael | Merged: the Decomposer | [Fauna](systems/fauna.md) |
| Rivers carry soil life downstream | Claude | Merged | [Fauna R10](systems/fauna.md#spreading) |
| No bacteria: slimes are the native detritivore and keystone | Michael (D13) | Merged | [Fauna](systems/fauna.md), [Life plan](life-plan.md) |
| A plan of the other creature types, layer by layer from the slime | Michael | Proposed | [Life plan](life-plan.md) |

## Parking lot

- Tectonic plates as the Landform Epoch, replacing `Hills`.

- The player as a selection pressure: hunting, chopping, planting change who breeds. Revisit when interaction starts.
- Fauna, later steps: grazers on the plants, then predators; camouflage as their first visible trait. Claude's herd draft (Herds per 32 m Range, Grazer on the boar body, Hunter on the wolf body, Coat as camouflage) is in the history of facet PR #4. After soil life.
- Plants that evolve defences (thorns, poison) where grazing is heavy. With fauna.
- Seasons and weather as a selection pressure. After slice 1.
- A naturalist's journal or species atlas that names and records what has evolved.
- Dungeon Core or survivors drawing their wild beasts from real populations (D1 keeps it a layer they could adopt).
