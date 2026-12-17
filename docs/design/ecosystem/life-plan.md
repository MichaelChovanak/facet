# Life plan: the creatures, layer by layer

*Proposed 2026-12-17 by Claude for Michael's review, from his steer: start with one basic creature that holds the ecosystem up, then work up; there are no bacteria, and slimes are the native keystone detritivore (D13). This is a plan, not a spec: each layer gets its own spec in `systems/` when it is next, and nothing here is built. Names are working names. Updated the same day with Michael's ideas (an earthworm-like Delver whose old ones bore rock, a symbiotic plant slime, pollinators and fruit eaters) and his question of evolution versus authoring. Questions for Michael are at the end (L1 to L9), each with Claude's pick.*

## The idea

The land holds the water; water and land hold the plants; the plants hold the creatures. The creatures are added the same way, from the bottom: each layer eats something that already exists, and does a job the layers above it need. A layer is added only once the one under it works and Michael has watched it (as D9 orders ground, then flora, then fauna).

Because there are no bacteria, **slimes are this world's rot, roots and soil**. That is what makes the world its own: the jobs that fungi, bacteria and worms do on Earth are done by slimes and a few slime-kin, so the bottom of the food web is something you can see crawling.

## Rules for every layer

1. **A job first.** Every creature type has a job that visibly changes the Ground, the plants or another creature (pillar 1, pillar 4). A creature that changes nothing is scenery and waits.
2. **It eats what exists.** A layer's food comes from a layer already built.
3. **The brain ladder.** Creatures climb one rung at a time, and only when seeing the behaviour matters: **field** (an amount per Column, no individuals, like the Decomposer Colony) → **drifter** (individuals that follow one smell uphill: food) → **needs** (food, water, flee from what eats it) → **groups** (herds, packs, swarms). Never learned behaviour or brains (vision non-goal).
4. **Evolution comes after a layer works.** Each layer starts as one species with no Dials; its Dials and splitting (Genome) come in a later step, once its loop is stable.
5. **The Epoch follows the timescale.** Creatures that shape the plants (soil, roots, pollen) run in the Greening beside them. Mobile animals that eat plants or each other run in the Wilding, on frozen flora (epochs R1). All of them run in the Present without evolution.
6. **Every type and species looks different** (Michael, 2026-12-17: visual diversity is how we judge the goal, a world as diverse as a rainforest). Each creature type gets its own body, and its Dials show strongly in shape, size, colour and pattern, so two species of one type are told apart at a glance. The plants follow the same rule with archetypes (tree, bush, grass, flowers, vines) instead of today's broadleaf, pine and palm.
7. **Everything dies into the slimes.** Dead creatures, dung and dead plants all end as Litter or Carcass, so the bottom layer is fed by every layer above it, and the loop closes.

## The layers

| # | Layer | Creature types (working names) | Job (what it changes) | Eats | Rung | Epoch |
|---|---|---|---|---|---|---|
| 1 | **Rot** | **Litter slime** (the Decomposer, [fauna.md](systems/fauna.md)) | Turns Litter into Humus; without it Litter piles up and burns | Leaf Litter | field | Greening, Present |
| 2 | **Rot, specialised** | **Log slime**: slow, hollows dead trunks into Humus over decades. **Mire slime**: lives in Lake and slow River beds, eats sunken Litter, and makes dark bottom muck (lake beds fill, shores turn to marsh). **Carrion slime**: eats Carcasses fast and blooms where things die | Each Litter kind and place has its own rot; wood stays on the floor longer than leaves (shelter later) | Deadwood, sunken Litter, Carcasses | field | Greening, Present |
| 3 | **Soil makers** | **Delvers** (Michael's earthworm-like creature): soft, blind tunnellers that eat Humus-rich earth. They **aerate** the soil and **carry organic matter down**. Old, large Delvers become **Borers** that tunnel into Bedrock and leave passages behind (see [Deep life](#deep-life-borers-and-caves)) | Mix Humus down into Topsoil and deepen it (they replace `humus_to_topsoil`, as Litter slimes replaced `litter_to_humus`); aerated soil holds more water (higher Water capacity where they live) | Humus (the slimes' leavings), and dirt | field (Borers: individuals, needs) | Greening, Present |
| 4 | **Plant partners** | **Plant slime** (Michael's idea): a slime that lives wrapped around plant roots as their medium. It **gives the plant water and richness**, refilling them by **drinking water and eating dirt**; the plant **shares its energy**, so the slime in effect lives on sunlight. **Pollinators**: small winged creatures that feed on flowers and carry pollen between them | Plant slime: plants grow where the Ground alone is too dry or too poor, and the slime lives only where plants feed it, so each needs the other. Pollinators: widen how far plants mate (Genome `mate_range`), so flowering plants mix across gaps and split less; plants out of their reach split more | Plant slime: water, dirt, plant energy. Pollinators: nectar, mostly from the flowers archetype | field (pollinators: a field of how many per Column) | Greening, Present |
| 5 | **Slime grazers** | **Slime snails** (or **Grubs**): small creatures that eat living slime off the litter and the logs | Keep slimes from eating a forest floor bare; a first predator-prey swing you can watch, at a tiny scale | Litter and Log slime | drifter | Greening, Present |
| 6 | **Fruit eaters and leaf eaters** | **Fruit eaters**: small climbers (up trees and vines) and fliers that eat fruit and drop the seeds far away in their dung; **Leaf creepers**: slow crawlers that eat the leaves of low plants and grass | Fruit eaters carry seeds far, and plant the dung's richness with them: big-fruited plants (the flora `seed` Dial) gain range they lack today, so they can spread across rivers and ridges. Creepers: grazing pressure on low plants (flora R24), favouring tough or bitter ones (plant defences, parked, come back here) | Fruit, live leaves | drifter, then needs | Wilding, Present (fruit eaters may need the Greening: L4) |
| 7 | **Small hunters** | **Snappers**: ambushers that wait in the litter and eat creepers, snails and fruit eaters; **Skimmers**: small fliers that catch pollinators over water | Second predator-prey swing; keep layer 6 from stripping the undergrowth | Layers 5 and 6 | needs | Wilding, Present |
| 8 | **Big grazers** | Herds of large plant eaters that need water every day (Claude's parked herd draft: grazers on grass and flowers, browsers on bushes, vines and low tree crowns) | Keep meadows open (trampling and grazing hold back forest), make trails to water, drop dung that feeds layer 1 | Grass, flowers, bushes, vines, low crowns | groups | Wilding, Present |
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
  Plants <-->|energy for water and richness; pollen| Partners[4 Plant slime, Pollinators]
  Rot --> Grazers5[5 Slime snails]
  Plants -->|fruit, leaves| Small6[6 Fruit eaters, Leaf creepers]
  Small6 -.->|seeds in dung| Plants
  Soil -.->|old Delvers bore| Deep[Borers: tunnels, deep life]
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
3. **Layer 4** (Plant slime, Pollinators), with the fruit eaters if L4 says so: the first creatures that change how plants evolve, so they go in the Greening before its species list freezes.
4. **Evolution for the field creatures**: slime species split by climate (wet and dry, warm and cold), shown as colour.
5. **Layers 5 to 7**: the first individuals (drifters), the first predator-prey swings, small enough to run headless.
6. **Layers 8 and 9**: the herd draft, revisited with everything under it working.
7. **Layers 10 and 11** when the rest holds.

## Deep life: Borers and caves

Michael's idea: Delvers that live long and grow large start boring through rock, and their tunnels grow their own underground ecosystem.

- A Delver that reaches `borer_age` becomes a **Borer**: one individual, drifting downward through Bedrock at `bore_rate`, leaving a tunnel about its own width. It eats rock dust for little energy and lives off what drains down from the soil above.
- Its tunnels are **caves made by life**. Litter and water wash in from above, so Litter slimes and Mire slimes follow; then grubs, then whatever eats them. Old tunnels near a River fill and drain with it.
- This is the natural-caves question O18 with a second answer: caves from life as well as from water. It needs the same thing O18 needs: Columns are 2D, so tunnels need a 3D Bedrock store (or a tunnel graph under the Columns). That makes deep life its own slice, after the surface layers work.

## Evolution or authoring

Michael's question: how much of this is discovered by evolution, and how much can we hand-author? The goal is ecosystems full of life; the route is open.

What to author and what to grow are two separate things. A **type** is a body plan, a diet and a job (a Delver, a pollinator, the tree archetype). A **variant** is a version of a type (a small, dry-country Delver; a tall, narrow, blue-leaved tree). A **species** is a named population of variants that no longer mixes with its neighbours.

| Option | Types | Variants | Species | Gains | Loses |
|---|---|---|---|---|---|
| **A. Pure evolution** (what PR 5's flora and Genome assume today) | authored | grown from one founder per type by Mutation | split by drift (D2) | Every species has a story ("split off by the river"); nothing is hand-placed (pillar 2 as written) | Slow and uncertain. Trees live long, so a few centuries is only a handful of generations: by Claude's rough estimate, drift alone moves a Dial a few hundredths, against a `species_distance` of 0.15, so most early variety would come from grass. Hard to tune: if it comes out dull, the fix is indirect |
| **B. Hand-authored catalog** | authored | authored | authored, placed where they fit | Guaranteed look, fast, cheap; every species can be drawn and named with care | Variety capped by what is authored; no species are born; pillar 2 rejects it; a world looks the same on every seed |
| **C. Assembly** | authored | an authored palette of variants per type, all scattered as founders | the variants that survive, sorted by the Ground | Variety from Year 0; who lives where still emerges from the land (pillar 1); deterministic and readable; costs no generations | Nothing new ever appears; the variety is what was authored |
| **D. Hybrid (recommended)** | authored | an authored **starting palette** per type, then Mutation | the palette's founders are species from the start; evolution splits more | Variety from Year 0 (C), plus local variety and new species over time (A); evolution is a bonus that can be slow without the world looking empty; a palette that's dull is fixed by authoring | Pillar 2's wording changes: designers author types, Dials and starting variants, never the final species list |

**Michael chose D (D14, 2026-12-17).** Author the types (every row of the layers table: what it is, what it eats, its job) because jobs and food links are where the design lives, and evolution won't invent a pollinator from a worm. Author a small palette of starting variants per type, spread over its Dials (wet and dry, tall and short, warm and cold). Let the Ground sort them, and let evolution add local versions and new species on top. For field creatures (slimes, Delvers, the plant slime), which have no individuals to mutate, the palette is the only variety at first: each variant is its own Colony field, and the Ground decides where each wins.

**What it changes in PR 5 (flora and Genome):**

- Flora R22 founds each Form as one Species at Dials 0.5 ± `founder_spread`. Under D it would place `founder_variants` per Form, each an authored Dial vector (from a palette in tuning), each its own founder Species. Genome R10 already names founders, so nothing else changes.
- The Genome's mechanics (R1 to R10) stay as they are; D only adds starting points.
- Field creatures need either one Colony field per variant (simplest) or a per-Column Dial mean; Genome R1 assumes individuals, so field creatures don't use Mutation until that is decided.
- The slice 1 check `min_species_target` (10 after 300 Years) becomes easy to meet with a palette, so it should count Species *born* in the run separately from founders, to keep evolution honest.

## Questions for Michael

| # | Question | Options | Pick | Why |
|---|---|---|---|---|
| L1 | Are there fungi, or do slimes do their jobs too (wood rot, root partners)? | A: slimes do it all. B: fungi exist beside slimes | A | Follows D13, and Michael's plant slime takes the root partner's job |
| L2 | Are there insect-like creatures (pollinators, creepers, snails)? | A: yes, small creatures of their own kinds (not real species). B: everything is slime-kin | A | Variety in body and movement reads from the air; slime-kin alone would look samey |
| L3 | Is the order above right: soil, then plant partners, then small animals, then big ones? | A: yes. B: big animals sooner | A | Each layer needs the one under it |
| L4 | Do pollinators and fruit eaters shape plant species (they set how far plants mate and spread)? | A: yes, both run in the Greening. B: pollinators in the Greening, fruit eaters in the Wilding. C: they are scenery | A | They change how plants spread and split, so they must run while plants still evolve, before the species list freezes |
| L5 | Do plants get defences (thorns, bitterness) once leaf eaters exist? | A: yes, but plant Dials are frozen by then, so only if the Wilding may also mutate plants. B: no | Open | Needs a change to epochs R2: worth deciding when layer 6 is next |
| L6 | Can engineers (dams, felling) change water and ground in the Present, which is frozen? | A: no, park them. B: allow small, local changes | A for now | D10 freezes the ground in the Present |
| L7 | Do slimes bud into wandering individuals, and do the games' monsters come from there? | A: yes, later. B: no | A | An original way for the field creature to climb the brain ladder, and it ties the ecosystem to the games (D1) |
| L8 | Do Borers make the caves (O18)? | A: yes, Borer tunnels are the first caves, and deep life grows in them. B: caves come from water (dissolution), Borers only widen them. C: both | C | Borers make caves anywhere life has been for long; water makes the big ones. Both need a 3D Bedrock store first |
| L9 | How much variety comes from evolution, and how much is hand-authored? | See [Evolution or authoring](#evolution-or-authoring) | **Decided: D, hybrid (D14)** | |
