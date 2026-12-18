# Flora

*Drafted 2026-12-17 by the flora build, on Michael's go-ahead to draft the specs and build on them; every rule is provisional until he reviews it. Rules are numbered (`flora R3`). Capitalized terms are in the [glossary](../glossary.md). Numbers are tuning names from [tuning.md](../tuning.md).*

**Owns:** a plant's life: Sprout, growth by Age, Spread, competition for Light and water, death and Litter; the Cover and Shade written into the Ground; disturbance (treefall gaps and fire, C7); the per-Column Patch summary other systems read.
**Serves pillars:** 1 (from the ground up), 2 (variety is grown), 4 (change you can see).
**Slice:** 1.

## Rules

### Plants and Forms

1. Every plant is one of five **Forms**, the archetypes Species evolve from (D16): **Grass**, **Flower**, **Bush**, **Tree** and **Vine**. Each Form's numbers are a row of the Forms table in tuning (`max_height`, `crown_ratio`, `crown_density`, `max_age`, `mature_years`, `growth`, `light_need`, `water_need`, `fertility_need`, `root_depth`, `warmth_opt`, `warmth_width`, `seed_count`, `seed_range`). Nothing else about a Form is special-cased except how a Vine climbs (R29) and how each Form is drawn (R26): which kinds of tree, bush or flower exist is grown by Species, not listed.
2. Flowers, Bushes, Trees and Vines are single **Plants** rooted at one Column. At most one Plant roots in a Column; crowding beyond that is settled by Light and water (R6 to R9).
3. Grass is a **Sward**: at most one per Column, holding its Species, its Genome and how much of the Column it covers (0 to 1). (A plant per tuft would be millions of plants.)
4. A woody Plant has a Species, a Genome ([Genome](genome.md)), an Age in Years, a height, and a count of hard Years. Its crown is a disc of radius `crown_ratio` × height around its root, covering every Column whose centre is inside it (always at least its own).

### What a plant measures (once a Year)

5. A plant's **vigor** (0 to 1) is the smallest of four factors, each 0 to 1, measured at its Columns: Light, Water, Soil and Warmth (the scarcest resource limits it). A Sward measures its own Column; a woody Plant averages Water over its crown and measures the rest at its root.
6. **Light factor:** the Light reaching the plant's height divided by its light need (`light_need` scaled by its `leaf` Dial), capped at 1. Light at a height is the Column's base Light (Ground R17) times what the crowns above it let through. Crowns sit in four **strata** by their top's height, split at `strata` (0.5, 3 and 10 m). A crown blocks `crown_density` (scaled by its `leaf` Dial) of the Light in its stratum over each Column it covers. A plant gets the Light let through by every stratum above its own and half of what its own stratum's other crowns block. Grass is in the lowest stratum and blocks nothing.
7. **Water factor:** the plant's water at the Column, its Moisture or the rain it drinks as it falls (`rain_water` × the Column's rain over `rain_mean`), whichever is more (D15), divided by the plant's water need (`water_need` scaled by its `stature`, `leaf` and `wax` Dials), capped at 1, times the Column's **share**: `water_supply` divided by the sum of the water needs of every crown and Sward over it (capped at 1, and weighting a Sward by its cover).
8. **Soil factor:** how much of its `root_depth` the loose Layers fill (Snow doesn't count; Bedrock counts only its weathered top, `rock_soil` m of fertility `rock_fertility`, D15), times its fertility over `fertility_need` (capped at 1). Fertility is the thickness-weighted mean of the loose Layers within `root_depth` of the surface (Ground R3). A Column whose top Layer is Snow, or that is under water (River, Lake or Sea), holds no plant.
9. **Warmth factor:** e^−((Warmth − `warmth_opt`) / width)², with width `warmth_width` scaled by its `leaf` Dial.

### Growth, death and Litter

10. **Growth:** each Year a woody Plant's height grows by `growth` × vigor (slowed by its `wax` Dial) toward its maximum height (its Form's `max_height` scaled by `stature`), and its Age by one. It makes seeds once its Age reaches `mature_years` (scaled by `stature`).
11. A Sward's cover grows by `grass_growth` × vigor × (1 − cover) and shrinks by `grass_dieback` × (1 − vigor) × cover each Year. A Sward under `grass_min_cover` is gone.
12. **Death:** a woody Plant dies when its Age passes `max_age`, when it has had `hard_years` Years in a row with vigor under `hard_vigor`, or by chance: `base_mortality` a Year, and while it is a seedling (shorter than `seedling_height`) also (1 − vigor) × `seedling_mortality`.
13. **Litter (Ground R14):** Litter takes the place of what is under it (decisions O40): the highest mineral Layer (Topsoil, Subsoil, Sand, Gravel), or the Bedrock if there is none, loses as much as the Litter adds, so life never moves the ground's height. Each Year a living plant drops `leaf_litter` m of Litter on every Column under its crown (a Sward: times its cover). A dying woody Plant drops `deadwood_litter` m per meter of its height on every Column under its crown. A tall tree dying opens a gap in the canopy by itself (C7's treefall gaps): nothing more is needed.
14. **Cover (Ground R15):** a Column's Cover is 1 − (1 − Sward cover) × (1 − `root_cover` × [a woody crown covers it]).
15. **Shade (Ground R16):** a Column's Shade is the share of Light the crowns over it block before it reaches the ground (R6).

### Spread

16. Each Year a mature woody Plant throws `seed_count` (scaled by its `seed` Dial) × vigor seeds; each lands at a random spot within `seed_range` (scaled by `seed`) of it, except that a share `far_seeds` of seeds (carried by wind or birds) land anywhere within `far_range` instead. A Sward with cover over 0.5 throws `grass_seeds` × cover seeds the same way. Counts are rounded at random (1.4 seeds is 1, or 2 with chance 0.4).
17. A seed's Genome comes from Genome R4 and R6, with a mate searched for within `mate_range`.
18. A woody seed sprouts if its Column is land, holds no woody Plant, and a seedling there would have vigor v (with the `seed` Dial's reserve): it sprouts with chance `establish` × v, at height `sprout_height`.
19. A grass seed on a Column with no Sward starts one at cover `grass_start` with chance `establish` × v. On a Sward of another Species it takes the Column over with chance `establish` × (v − the resident's vigor) when that is positive. On its own Species, it adds nothing.

### Disturbance (C7)

20. **Fire:** each Year, `fire_rate` fires per km² of land start, each at a random land Column. A fire burns a Column only if the Column is dry (its water, as in R7, under `fire_dryness`) and has fuel (a Sward, a crown or Litter); a burning Column spreads to each of its 8 neighbours with chance `fire_spread` × dryness, where dryness is 1 − water / `fire_dryness`. A burned Column's Litter becomes Topsoil (ash), so its height stays put (O40), and its Sward's cover drops to `grass_start` (grass comes back from roots). A woody Plant rooted there dies with chance `fire_kill`, or `fire_kill_tall` if it is taller than `fire_tall`.
21. Treefall gaps are R12 and R13: no separate rule.

### The Greening and the Present

22. **Founders (D14):** the Greening starts bare. Each Form has a small authored palette of variants (`variants`), each a Plant Dial vector and its own founder Species. For each variant, the Greening places `founders_per_variant` founders at random land Columns where a seedling of that Form and those Dials would have vigor of at least `founder_vigor` (tried up to `founder_tries` times each). Each founder carries the variant's Dials plus a random spread up to `founder_spread`. The Ground then sorts the variants, and Mutation and splits add Species on top (genome R6 to R9).
23. Flora runs once a Year: in the Greening every Step (`greening_step`), in the Present at the end of each fourth Season. The order inside a Year is: measure (R5 to R9), grow (R10, R11), die (R12), fire (R20), seed (R16 to R19), then write Litter, Cover and Shade (R13 to R15) into the Ground, then the Ground's own Year (water, erosion at `life_erosion_scale`, soil). Same seed, same plants.
24. **Grazing (for the Wilding):** another system may remove leaf from a Column of one Form. From a Sward it removes cover (`grass_leaf_kg` kg per unit of cover); from woody Plants of that Form whose crowns cover the Column and reach under `graze_height`, it removes leaf, which lowers their next Year's vigor by the share removed; a seedling grazed down to nothing dies.

### The Patch summary

25. Each Year, after R23's order, every Column gets a **Patch**: leaf mass (kg) of each Form over it, split into what is under `graze_height` and what is above it; wood mass (kg) of the woody Plants rooted there; the tallest crown's height; the Species with the most leaf over it; Cover and Shade. Systems that read plants read Patches, not Plants.

### Looks (pillar 4)

26. Every Form has its own **grower** (D16), and every Plant Dial changes what it grows ([Genome](genome.md) Plant Dials): a Tree grows a trunk and a crown whose shape runs from a spire of cones through a round dome and a flat umbrella to a tall bare column topped with fronds (`crown`), with more or fewer limbs (`branching`), up-swept or weeping (`droop`), buttress roots on the tallest; a Bush grows several stems from the ground into a mound, a spiky rosette or arching fronds (`crown`); a Flower grows stalks with flat, round or spiked bloom heads (`crown`), nodding when `droop` is high; a Vine winds up the trunk of the Tree it climbs and hangs strands from its crown, or creeps along the ground with none; Grass grows tufts of blades, tall and upright or short and arching. Leaf colour is one of `leaf_hues` (the `hue` Dial) in one of four shades (`wax`), bark one of `bark_tones` (`bark`), flowers and fruit one of `bloom_hues` (`bloom`); `leaf` scales leaf clumps, `seed` sets fruit size and number, `stature` the height.
27. A Plant is re-grown (its chunks rebuilt) only when its drawn height moves to a new one of `drawn_sizes` steps between `seedling_height` and its maximum, when it starts bearing fruit, or when it dies (C3, Ground R21). A Plant under `seedling_height` isn't drawn.
28. A Sward is drawn as tufts of its Grass (R26), one per Column, shown where a hash of the Column is under its cover once that cover reaches `grass_shown`; the ground under it takes the tint of its `hue`. Land Topsoil with no Sward shown is drawn as bare soil.

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| form, root Column | enum, int | Plant | Never change |
| species, dials | id, list | Plant | Genome |
| age | float, Years | Plant | |
| height | float, m | Plant | |
| hard_years | int | Plant | Years in a row under `hard_vigor` |
| vigor, factors | float 0..1 | Plant | Last Year's, for inspecting |
| grazed | float 0..1 | Plant | Leaf removed this Year (R24) |
| species, dials, cover, vigor | id, list, float, float | Sward | One per Column at most |
| patch | Patch | Column | R25 |
| year | int | Flora | Years since the Greening began |

## Observer input

- Inspect a plant: Form, Species, ancestry, Age, height, vigor and which factor limits it ("short of water"), and its Dials in words.
- Overlays: dominant Species, dominant Form, canopy height, vigor, Shade, Cover.
- Headless: `--living-shape` writes the Greening's maps, a timelapse and a Species list; `--living-epoch greening|present` opens the game on them.

## Edge cases

- When a seed lands off the Living map, then it is lost.
- When a Column's ground under a Plant erodes to Bedrock in the Greening, then the Plant's Soil factor drops and it dies like any starving plant.
- When a River or Lake comes to cover a rooted Plant's Column (Present seasons don't move them; the Greening's erosion barely does), then the Plant dies that Year.
- When every plant of every Form dies, then the Greening goes on bare until `greening_years_max` and the report flags it (a failure of the rules to fix in tuning, not to patch by hand).
- When a plant is grazed past all its leaf, then a seedling dies and a grown Plant only has a hard Year.
- When two woody seeds land on the same empty Column in one Year, then the first to be tried takes it (plants are tried in a fixed order).

## Interactions

- **Ground:** reads Moisture, Layers (Soil), base Light and Warmth; writes Litter, Cover and Shade (Ground R14 to R16).
- **Genome:** a seed's Dials, Mutation and splitting; Dials' effects.
- **Epochs:** the Greening runs Flora with Mutation and splitting; the Present runs it without them; the Greening is Settled when the Species count and every Species' land share stop changing (epochs R3).
- **Fauna (later):** reads Patches; removes leaf by R24; drops dung and carcasses as Litter.
- **Rendering (facet):** grows each Plant with the existing growers (R26 to R28).

### Vines and Flowers (D16)

29. **Vines climb:** a Vine's **host** is the tallest Tree rooted in its own Column or one of its 8 neighbours. With a host it grows toward `vine_reach` × the host's height (whatever its own `max_height`), so it reads Light at the host's top stratum, and its crown is a small disc at its root. With no host it is a creeper no taller than its row's `max_height`. When its host dies it falls back to a creeper.
30. **Flowers** are short-lived Plants (their row: a few Years, maturing in one), so meadows turn over and colour shifts Year to Year; they bear their bloom as their fruit (R26).

## Feel targets

- After 300 Years, valleys and slopes read differently from the air: woods on deep wet valley soil, different Tree Species on thin dry ridges and on the coast, Vines hanging in the wettest woods, flowering meadows and scrub where trees haven't closed in or fire passed. Close up, a wood holds trees of several shapes and colours side by side, like a rainforest.
- Inside a wood, old trees stand apart over a shaded floor with seedlings waiting in gaps.
- Flying over the Present for a few Years, trees visibly step up in size, some die, gaps fill.

## Open

See [decisions](../decisions.md#open) O19 to O31 and O40 to O43.
