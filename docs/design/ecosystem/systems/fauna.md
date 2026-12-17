# Fauna: soil life

*Reworked 2026-12-17 from Michael's steer: start with one small, brainless creature that holds the rest of the ecosystem up, like springtails or nematodes eating leaf litter, before anything that grazes or hunts. Written by Claude for his review; nothing here is built. Rules rest on the picks in [decisions](../decisions.md#fauna-questions-for-michael) F2, F3 and F5 to F8, provisional until he answers; D13 settled the rest. Rules are numbered (`fauna R3`). Capitalized terms are in the [glossary](../glossary.md). Numbers are tuning names from [tuning](../tuning.md).*

**Owns:** the Decomposers: where they live, what they eat, how they grow, spread and die, and what they do to the Ground.
**Serves pillars:** 1 (from the ground up: they live where the Litter, water and warmth let them), 3 (headless), 4 (they show).
**Slice:** 1b, Soil life (F3): buildable on slice 0 now with the test Litter brush, then fed by Flora's Litter.

## The idea

The land holds the water and the plants; the plants feed the creatures. The first creature is the one that closes the loop: a **Decomposer** that lives in the Litter, eats dead plant matter and turns it into Humus. Without it, Litter piles up, burns (flora R20) and locks its richness away. With it, a forest floor turns dark and rich, and plants grow better on it. It is the keystone, not the show.

It has no brain and no behaviour. It is not even simulated as individuals: a Column holds an amount of Decomposers (a **Colony**, in g per m²), the way it holds an amount of water. It eats what is under it, grows when fed, sleeps when dry or cold, starves when there is nothing, and creeps to its neighbours. Everything else follows from that.

## Rules

### What it is

1. A **Decomposer** is a tiny slime (D13: there are no bacteria in this world, so slimes do the rotting). It is drawn from facet's slime. Every Column of the Living map holds a **Colony**: its Decomposer biomass, in g per m², from 0 to `colony_max`.
2. Slice 1b has one species and no Dials: it does not evolve yet (F2). Dials and splitting come in a later step, by the [Genome](genome.md) rules.

### Living

3. **Activity:** a Colony is active in proportion to how wet and warm its Column is: 0 below `active_moisture_min` Moisture or `active_warmth_min` Warmth, rising linearly to 1 at `active_moisture` and `active_warmth` (the smaller of the two counts). Under a River, Lake or Sea, activity is `drowned_activity`.
4. **Eating:** each Step, a Colony eats up to `eat_rate` × colony × activity of Litter, never more than the Column has (its Litter Layer's thickness × `litter_density`). Carcasses wait for later fauna (F5).
5. **What eating makes:** the Litter eaten becomes Humus on that Column, volume for volume, as in Ground R14, so ground height never moves because of life (flora O40).
6. **Growth:** a Colony grows by `growth_yield` × what it ate, and loses `upkeep` × colony each Year, scaled by its activity but never below `dormant_upkeep`. It never passes `colony_max`: there it eats only what its upkeep needs.
7. **Death:** what upkeep takes is gone; a Colony under `colony_min` becomes 0. Dead Decomposers don't become Litter (they are too small to count).
8. **Dormancy:** an inactive Colony (dry or cold) eats nothing and loses only `dormant_upkeep`, so it outlasts a dry spell or a cold Season and wakes when the Column does.

### Spreading

9. **Creeping:** each Year, `creep_share` of every Colony moves to its 8 neighbours, shared in proportion to their Litter; none goes to a neighbour more than `creep_climb` m higher. So Colonies spread toward food, about one Column a Year, and a forest is colonized from its edges.
10. **Drifting:** each Year, `drift_share` of a Colony on a Stream or River Column is carried to the next Column downstream, so rivers seed their banks and deltas.
11. **Founders:** the Living map starts with no Decomposers. At the start of the Greening (or of the Present, when built on slice 0: F3), `founder_colonies` random land Columns get `founder_colony` each.

### What it does to the Ground

12. **Litter decay is theirs** (D13): with no bacteria, Ground R14's Litter to Humus rate becomes `litter_decay_bare`, only the slow crumbling of dry Litter, and runs everywhere; the Decomposers' eating (R4, R5) comes on top. So the same Litter is Humus within a few Years in a wet, warm, colonized forest, and lies for decades on a cold, dry or uncolonized slope.
13. They change nothing else: not Topsoil, Cover, Shade or the ground's height.

### In the Epochs

14. Decomposers run in the Greening and the Present, every Step, before the soil building (Ground R20 becomes: water, erosion, Decomposers, soil, shade). They don't evolve (R2); with Dials later, they would evolve only in the Greening (epochs R6). The Wilding stays for the mobile animals that come later (F7).
15. Same seed, same Colonies: founders are seeded, and Columns update in a fixed order.

### Seeing them

16. Near the observer (within `decomposer_draw_range`), a Column's Colony is drawn as tiny slimes on the ground, one per `colony_per_slime` g per m² up to `slimes_per_column`, creeping slowly over the Litter; inactive ones are dull and still. Drawn slimes never change the Colony (pillar 3).
17. An overlay shows Colony density, and another how fast Litter decays there. Inspecting a Column (**U**) adds its Colony and activity. The headless viewer gains a Colony map for each Epoch from the Greening on; the report gives the total Decomposer mass and the share of land colonized.

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| colony | float, g per m² | Column | R1 |
| activity | float 0..1 | Column | Derived each Step (R3) |
| eaten | float, kg per Year | Column | For the decay overlay (R17) |

## Observer input

- **O** cycles the Colony and decay overlays with the Ground's.
- **L** (the test Litter brush) feeds them: drop Litter and watch a Colony move in and turn it to Humus.
- A test key seeds a Colony under the crosshair (F3), so soil life can be watched on slice 0's map before plants exist.

## Edge cases

- When a Column has no Litter, then its Colony eats nothing and starves or creeps away (R6, R9).
- When a Colony's Column floods, then it is nearly inactive (`drowned_activity`) and lives on at its dormant upkeep.
- When fire burns a Column's Litter (flora R20), then its Colony goes hungry (the burned Litter is Topsoil now); the fire doesn't kill it (it lives in the soil) (F6).
- When every Colony dies out, then Litter decays only at `litter_decay_bare`; the report flags it, nothing is reseeded.
- When the Present runs, then Colonies keep living, eating and spreading; nothing evolves.

## Interactions

- **Ground:** reads Moisture, Warmth, the water kind and Flow direction; turns Litter into Humus (R5, R12).
- **Flora:** feeds them through Litter (flora R13). They feed Flora back through Humus, the richest and wettest Layer (Ground R3), and thin the fuel fires burn (flora R20). No new interface: both sides only touch the Litter and Humus Layers.
- **Genome:** not yet (R2).
- **Later fauna:** whatever eats Decomposers, or leaves a Carcass for them, builds on the Colony field (F5, F7).

## Feel targets

- In the Present on slice 0's map, Litter dropped beside a Colony is gone in a few Years, a dark Humus patch in its place; Litter dropped far away lies for decades until a Colony creeps over.
- After the Greening, a dig in a wet broadleaf forest shows thick Humus under thin Litter; a dry pine wood keeps a deep, slow Litter mat, and burns more.
- Up close in a forest, small slimes creep over the leaf litter, more where it's wet.

## Open

All are in [decisions](../decisions.md#fauna-questions-for-michael) F1 to F8, each with Claude's pick, built as the pick until Michael answers.
