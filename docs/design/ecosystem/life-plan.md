# Life plan: the creatures, layer by layer

*Proposed 2026-12-17 by Claude for Michael's review, from his steer: start with one basic creature that holds the ecosystem up, then work up; there are no bacteria, and slimes are the native keystone detritivore (D13). This is a plan, not a spec: each layer gets its own spec in `systems/` when it is next, and nothing here is built. Names are working names. Questions for Michael are at the end (L1 to L8), each with Claude's pick.*

## The idea

The land holds the water; water and land hold the plants; the plants hold the creatures. The creatures are added the same way, from the bottom: each layer eats something that already exists, and does a job the layers above it need. A layer is added only once the one under it works and Michael has watched it (as D9 orders ground, then flora, then fauna).

Because there are no bacteria, **slimes are this world's rot, roots and soil**. That is what makes the world its own: the jobs that fungi, bacteria and worms do on Earth are done by slimes and a few slime-kin, so the bottom of the food web is something you can see crawling.

## Rules for every layer

1. **A job first.** Every creature type has a job that visibly changes the Ground, the plants or another creature (pillar 1, pillar 4). A creature that changes nothing is scenery and waits.
2. **It eats what exists.** A layer's food comes from a layer already built.
3. **The brain ladder.** Creatures climb one rung at a time, and only when seeing the behaviour matters: **field** (an amount per Column, no individuals, like the Decomposer Colony) → **drifter** (individuals that follow one smell uphill: food) → **needs** (food, water, flee from what eats it) → **groups** (herds, packs, swarms). Never learned behaviour or brains (vision non-goal).
4. **Evolution comes after a layer works.** Each layer starts as one species with no Dials; its Dials and splitting (Genome) come in a later step, once its loop is stable.
5. **The Epoch follows the timescale.** Creatures that shape the plants (soil, roots, pollen) run in the Greening beside them. Mobile animals that eat plants or each other run in the Wilding, on frozen flora (epochs R1). All of them run in the Present without evolution.
6. **Everything dies into the slimes.** Dead creatures, dung and dead plants all end as Litter or Carcass, so the bottom layer is fed by every layer above it, and the loop closes.

## The layers

| # | Layer | Creature types (working names) | Job (what it changes) | Eats | Rung | Epoch |
|---|---|---|---|---|---|---|
| 1 | **Rot** | **Litter slime** (the Decomposer, [fauna.md](systems/fauna.md)) | Turns Litter into Humus; without it Litter piles up and burns | Leaf Litter | field | Greening, Present |
| 2 | **Rot, specialised** | **Log slime**: slow, hollows dead trunks into Humus over decades. **Mire slime**: lives in Lake and slow River beds, eats sunken Litter, and makes dark bottom muck (lake beds fill, shores turn to marsh). **Carrion slime**: eats Carcasses fast and blooms where things die | Each Litter kind and place has its own rot; wood stays on the floor longer than leaves (shelter later) | Deadwood, sunken Litter, Carcasses | field | Greening, Present |
| 3 | **Soil makers** | **Delvers**: soft, blind slime-kin that tunnel through the soil eating Humus-rich earth and leaving it mixed and deeper | Turns Humus into Topsoil (they replace `humus_to_topsoil`, as Litter slimes replaced `litter_to_humus`) and loosens soil so it holds more water | Humus (the slimes' leavings) | field | Greening, Present |
| 4 | **Plant partners** | **Root slime**: lives on plant roots, carries water and richness to them for sugar; a forest with it grows on poorer, drier ground. **Pollen flitters**: tiny winged creatures that carry pollen between flowers | Root slime: widens where plants can grow. Flitters: widen how far plants mate (Genome `mate_range`), so flowering plants mix across gaps and split less; plants out of their reach split more | Plant sugar, nectar | field (flitters: a field of how many per Column) | Greening, Present |
| 5 | **Slime grazers** | **Slime snails** (or **Grubs**): small creatures that eat living slime off the litter and the logs | Keep slimes from eating a forest floor bare; a first predator-prey swing you can watch, at a tiny scale | Litter and Log slime | drifter | Greening, Present |
| 6 | **Leaf eaters, small** | **Leaf creepers**: slow crawlers that eat the leaves of low plants and grass; **Seed hoarders**: small runners that eat seeds and bury some, planting them where seeds would never fall | Creepers: grazing pressure on low plants (flora R24), favouring tough or bitter ones (plant defences, parked, come back here). Hoarders: carry seeds uphill and across, spreading plant species | Live leaves, seeds | drifter, then needs | Wilding, Present |
| 7 | **Small hunters** | **Snappers**: ambushers that wait in the litter and eat creepers, grubs and hoarders; **Skimmers**: small fliers that catch flitters over water | Second predator-prey swing; keep layer 6 from stripping the undergrowth | Layers 5 and 6 | needs | Wilding, Present |
| 8 | **Big grazers** | Herds of large plant eaters that need water every day (Claude's parked herd draft: grazers on grass, browsers on shrubs and low crowns) | Keep meadows open (trampling and grazing hold back forest), make trails to water, drop dung that feeds layer 1 | Grass, shrubs, low crowns | groups | Wilding, Present |
| 9 | **Big hunters** | Packs that hunt the big grazers | Move the herds (grazers avoid hunted ground, so plants regrow there); leave Carcasses for Carrion slime | Layer 8 | groups | Wilding, Present |
| 10 | **Engineers** | **Dam makers** that block Streams and flood valleys; **Fellers** that bring down trees | Change water and light at a scale you see from the air | Wood, bark | needs, groups | open: they move water the Present has frozen (L6) |
| 11 | **Giants** | **Budded slimes**: a Litter or Mire Colony grown rich enough buds off a wandering slime that grows as it eats and splits when big. The largest are facet's giant slimes | The field creature makes individuals: the slime line climbs the brain ladder itself, and the games' monsters (D1) can come from it | Whatever their parent slime eats | drifter, then needs | Greening, Present |

## The food web it builds

```mermaid
flowchart BT
  Ground[Ground: water, soil, light, warmth] --> Plants[Plants]
  Plants -->|leaf and wood Litter| Rot[1-2 Rot: Litter, Log, Mire slimes]
  Rot -->|Humus| Soil[3 Delvers: Humus to Topsoil]
  Soil --> Ground
  Plants <-->|sugar, water, pollen| Partners[4 Root slime, Pollen flitters]
  Rot --> Grazers5[5 Slime snails]
  Plants --> Small6[6 Leaf creepers, Seed hoarders]
  Grazers5 --> Hunters7[7 Snappers, Skimmers]
  Small6 --> Hunters7
  Plants --> Big8[8 Big grazers]
  Big8 --> Big9[9 Big hunters]
  Big8 -->|dung| Rot
  Big9 -->|Carcasses| Rot
  Hunters7 -->|Carcasses| Rot
  Rot -.->|buds| Giants[11 Budded slimes]
```

## Suggested order of building

1. **Layer 1, Litter slime** (soil life, slice 1b). On slice 0's map now, or with flora.
2. **Layers 2 and 3** (more rot, Delvers): the soil becomes fully alive; still only fields, cheap.
3. **Layer 4** (Root slime, Pollen flitters): the first creatures that change how plants evolve, so they go in the Greening before its species list freezes.
4. **Evolution for the field creatures**: slime species split by climate (wet and dry, warm and cold), shown as colour.
5. **Layers 5 to 7**: the first individuals (drifters), the first predator-prey swings, small enough to run headless.
6. **Layers 8 and 9**: the herd draft, revisited with everything under it working.
7. **Layers 10 and 11** when the rest holds.

## Questions for Michael

| # | Question | Options | Pick | Why |
|---|---|---|---|---|
| L1 | Are there fungi, or do slimes do their jobs too (wood rot, root partners)? | A: slimes do it all. B: fungi exist beside slimes | A | Follows D13: one native kingdom of rot makes the world its own, and slimes are what facet already draws |
| L2 | Are there insect-like creatures (flitters, creepers, snails)? | A: yes, small creatures of their own kinds (not real species). B: everything is slime-kin | A | Variety in body and movement reads from the air; slime-kin alone would look samey |
| L3 | Is the order above right: soil, then plant partners, then small animals, then big ones? | A: yes. B: big animals sooner | A | Each layer needs the one under it |
| L4 | Do pollinators shape plant species (they set how far plants mate)? | A: yes, in the Greening. B: they are scenery | A | A creature that changes how plants split is pillar 2 at work |
| L5 | Do plants get defences (thorns, bitterness) once leaf eaters exist? | A: yes, but plant Dials are frozen by then, so only if the Wilding may also mutate plants. B: no | Open | Needs a change to epochs R2: worth deciding when layer 6 is next |
| L6 | Can engineers (dams, felling) change water and ground in the Present, which is frozen? | A: no, park them. B: allow small, local changes | A for now | D10 freezes the ground in the Present |
| L7 | Do slimes bud into wandering individuals, and do the games' monsters come from there? | A: yes, later. B: no | A | An original way for the field creature to climb the brain ladder, and it ties the ecosystem to the games (D1) |
| L8 | Caves (O18), when they come: their own creatures (cave slimes feeding on what washes in)? | A: yes, a layer of its own after caves. B: no | A | Caves are parked; noted so the plan has a place for them |
