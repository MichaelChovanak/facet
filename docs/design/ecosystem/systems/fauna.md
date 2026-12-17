# Fauna

*Draft of 2026-12-17, written by Claude for Michael's review; nothing here is built. Every rule rests on the picks in [decisions](../decisions.md#fauna-questions-for-michael) F1 to F12, which are provisional until Michael answers them. Rules are numbered so specs can cite them (`fauna R3`). Capitalized terms are in the [glossary](../glossary.md). Numbers are tuning names from [tuning](../tuning.md).*

**Owns:** where animals live, what they eat and drink, how many there are, how they are born, die, move and evolve, and what they give back to the Ground.
**Serves pillars:** 1 (from the ground up: animals live where the plants and water let them), 2 (variety is grown: animal species split off like plants), 3 (headless), 4 (every animal Dial shows).
**Slice:** 2 (the Wilding), after slice 1 has produced varied flora (D9).

## How it fits

- **After flora.** The Wilding ([Epochs](epochs.md) 4) runs on the frozen flora species (epochs R2), so animals read plants and never change their species. Plants still grow back, spread and die under the animals, as they will in the Present.
- **Herds, not brains** (vision non-goal: no brains or learned behavior). The simulation keeps **Herds**: a count of animals of one species in one Range, with the herd's mean Dials. An individual animal exists only when the observer is near enough to see it, and it is drawn from its Herd (R20). This is what keeps centuries of Wilding headless and affordable, the way Columns keep the Ground affordable (C8).
- **Bodies from facet's beasts.** Animal Forms are built from the bodies facet already has (`beast.rs`: boar, wolf, rat, toad, bat), the way plant Forms come from the tree growers (C3). Their fighting moves are not used: nobody is attacked by them (D3).

## Rules

### Forms and Dials

1. An animal **Form** is a body plan with a fixed Diet and way of moving. Slice 2 builds two (F2):

| Form | Body | Diet | Eats | Moves |
|---|---|---|---|---|
| Grazer | facet's boar, reshaped by its Dials | Plants | Edible plant mass within its Reach | Walks; wades Streams, not Rivers |
| Hunter | facet's wolf, reshaped by its Dials | Animals | Grazers | Walks; wades Streams, not Rivers |

   Later Forms (rat-like Gnawer, toad-like Hopper, bat-like Flier) wait for a later slice (F2).
2. Each Form has a few heritable **Dials**. Every Dial shows on the body (pillar 4) and costs something, so no genome wins everywhere (vision, degenerate outcomes):

| Dial | Forms | Shows as | Gives | Costs |
|---|---|---|---|---|
| Size | both | body scale, `size_min` to `size_max` | more food per bite, longer life, beats smaller Hunters' prey choice (R12) | eats more (R6), fewer young (R9) |
| Reach | Grazer | leg and neck length, 0.5 m to `graze_height` | reaches more of the woody leaf under `graze_height` (a share Reach / `graze_height` of it; Swards are always in reach) | more food per body (R6) |
| Legs | both | leg length and stance | Speed: escapes (Grazer) or catches (Hunter) more often (R12) | more food per body |
| Coat | both | coat color, a point in the same color space as the ground and plant colors | Camouflage: a Coat close to the color of where it lives is seen less often (R12) | none: its cost is that the best color differs by place |
| Brood | both | how many young follow the adults | more young per birth (R9) | each young is smaller and dies more often in its first Year (R10) |
| Flocking | Grazer | how tight and how big a group walks together when drawn | safety in numbers (R12) | the Herd strips its Range faster (R7) |

3. Dials vary, mutate and split species by the [Genome](genome.md) rules shared with plants (genome R1 to R10, with each Dial stored 0 to 1 across the range in the table above): an animal species splits off once its Herds' mean Dials drift past `animal_species_distance` from their parent species and they no longer interbreed with it (D2 read for animals, F5). A new species gets a generated name and a stable look. Because the simulation keeps Herds, not animals (F1), the Genome's organism is a Herd here: see R18 and decisions O32.

### Where animals live

4. The Living map is divided into **Ranges**, squares of `range_size` (F1). Each Range holds at most one Herd per animal species, and reads its Columns' Ground (Moisture, Warmth, water) and Flora Patches (edible mass per Form, canopy height, Cover).
5. **Water:** an animal needs to drink. A Range is Drinkable when a Stream, River or Lake lies within `drink_range`, or its mean Moisture is above `forage_moisture` (animals get their water from wet plants). A Herd in a Range that isn't Drinkable moves out (R13). The Sea is not drinkable. So game trails lead to rivers and lakes, and dry uplands are visited, not lived in.

### Eating

6. Size is body mass in kg. Each Step, an animal of Size *s* needs its Form's `food_need` × *s*^0.75 kg of food per Year, scaled by the Step (bigger animals need more, but less per kg). Reach and Legs add `dial_upkeep` each to that need at their top of range. It eats in its own Range first.
7. **Grazers** eat leaf within their Reach from a Column's Patch ([flora R25](flora.md#the-patch-summary)): a Sward's leaf and the reachable share of woody leaf under `graze_height`. Eating removes it through Flora's grazing rule ([flora R24](flora.md)), which decides what that does to a plant. A Grazer prefers the Form with the most edible mass in reach. What a Herd can't find in its Range it seeks in neighboring Ranges (R13). Grazed plants regrow at Flora's pace, so a Range's carrying capacity is its plants' regrowth, not a number (F7).
8. **Hunters** eat Grazers (R12). A kill gives `meat_yield` × the prey's Size of food; what one Hunter doesn't eat in its Step is left as a Carcass (R16).

### Birth, growth and death

9. **Birth:** once a Year, in the Season `birth_season`, every adult female (half the Herd, F8) in a Herd that ate at least `breed_fed` of its need over the Year gives birth to Brood young, scaled by (`size_ref` / Size)^`brood_size_cost`, so big animals have fewer young.
10. **Young** are adults after `adult_age` × (Size / `size_ref`)^0.25 Years. In their first Year they die at `young_mortality` each Season, times Brood / the Form's middle Brood.
11. **Death:** an animal dies of hunger when it has eaten less than `starve_fed` of its need for `starve_seasons` Seasons in a row; of old age past `lifespan` × Size; or when a Hunter catches it (R12).
12. **The hunt:** each Step, a Hunter Herd tries `hunts_per_season` hunts per Hunter in its Range. A hunt picks a Grazer Herd there by how easy it is to see (Camouflage: the distance between the Grazer's Coat and the Range's ground-and-plant color, reduced by Cover; weighted by `camo_weight`; Flocking makes a big herd easier to find, but each animal in it safer) and succeeds with chance `hunt_base` × (Hunter Legs / Grazer Legs) × (1 − Flocking × `flock_safety`), and only on prey up to `prey_size_max` × the Hunter's Size. A Hunter's own Coat hides it the same way, which raises its chance.

### Moving

13. **Migration:** each Step, a Herd sends animals to neighboring Ranges when they would eat better there: the share that moves grows with how short of food or water the Herd was (`move_rate`). A Herd never crosses a River or Lake Column, or a slope past `climb_angle`, so Rivers and ridges split populations, which is how species split by place (R3).
14. Young leave their parents' Range at `disperse_share` a Year, so empty land is found.
15. **Founders:** the Wilding starts with `founder_herds` Herds of each Form, of `founder_count` animals, at random Ranges with water and food, each with the Form's middle Dials (F6). Hunter founders arrive after `hunter_delay` Years, so Grazers can spread first.

### Back to the Ground

16. Dung and Carcasses become Litter: `dung_share` of what each animal eats, and every Carcass's whole mass, is spread as Litter over its Range's Columns at `litter_density`, through the Ground's soil building ([ground R14](ground.md#life-on-the-ground)). So rich meadows grow richer where herds rest.
17. Trampling is not built: animals don't reduce Cover or wear paths (F9).

### Evolution, in the Wilding only

18. **Inheritance (genome R4 to R8 for Herds, O32):** a Herd's young take its mean Dials, mated with every same-species Herd within `mate_range` weighted by their adults; Mutation (genome R6, with `animal_mutation` as the spread) moves each newborn cohort's mean by a normal amount shrinking with the square root of its births. A Herd's mean is the weighted mean of its survivors and newcomers, so Herds that eat, hide and breed better shift the mean their way (selection), and migrants mix neighbouring Herds (gene flow). Splitting (genome R8) runs its two-means over Herds weighted by their counts.
19. **No evolution in the Present** ([epochs R6](epochs.md#rules)): the Present runs R4 to R17 with no Mutation and no splitting. Herds keep their species' Dials.

### Seeing them

20. Near the observer (within `animal_draw_range`), each Herd is drawn as its animals, built from its Form's body and its Dials, placed on the Range's Columns where its food is, walking, grazing and resting together by Flocking; Hunters roam after the Grazers they hunt. These animals are only drawn: what they do on screen never changes the Herd (pillar 3). Away from the observer, Ranges are only numbers (D5).
21. **Inspect:** looking at an animal shows its species, its parent species, its Dials, its Herd's size and how fed it is. Overlays show each Form's numbers per Range (Grazers, Hunters, and grazing pressure: the share of edible plant mass eaten last Year).

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| form | enum (Grazer, Hunter) | Species | R1 |
| dials | Size, Reach, Legs, Coat (3 floats), Brood, Flocking | Species (mean), Herd (mean) | R2, R18 |
| name, parent | text, Species id | Species | R3, generated |
| species | Species id | Herd | |
| adults, young | int each | Herd | |
| fed | float, 0 to 1 | Herd | Share of its need it ate last Step |
| hungry_seasons | int | Herd | R11 |
| range | Range index | Herd | |
| drinkable | bool | Range | R5, from the frozen Ground and Moisture |
| color | 3 floats | Range | Mean ground and plant color, for Camouflage (R12) |
| carcass | kg | Range | Turns into Litter (R16) |

## Observer input

- Look at an animal: inspect it (R21).
- **O** cycles the animal overlays with the Ground ones.

## Edge cases

- When a Herd falls to 0 animals, then it is gone; when a species has no Herds, it is extinct and stays in the species list as extinct (it can still be inspected in the atlas, later).
- When a Form dies out in the Wilding, then the run is flagged, not reseeded (like `min_species_target` for flora); fallback F10.
- When Grazers eat a Range bare, then they starve or leave (R11, R13); the plants come back at Flora's pace. A crash is allowed.
- When Hunters eat every Grazer in reach, then they starve the same way.
- When a Herd's Range turns out to be an island (every way out crosses a River or a cliff), then it lives or dies there; it is never moved by hand.
- When a Grazer's Reach is below the lowest edible mass in a Range (only tall trees), then it finds nothing there.
- When the observer comes near a Range whose Herd is 0, then no animals are drawn; numbers on screen never round 0.4 animal up.
- When a drawn animal walks into a Range the Herd doesn't hold, then it turns back (drawing follows the Herd, R20).

## Interactions

- **Flora:** reads each Column's Patch (flora R25: leaf per Form under and over `graze_height`, wood, tallest crown, dominant Species, Cover, Shade) and removes leaf by flora R24 (`Flora::graze(column, form, kg)` returns what was eaten). Flora owns what grazing does to a plant. Plants don't evolve against animals (F4).
- **Genome:** owns Dials, Mutation, species distance, splitting and naming for both plants and animals (R3, R18); this spec only lists the animal Forms and Dials.
- **Ground:** reads Moisture, Warmth, water (Rivers, Lakes, Sea) and Slope; adds Litter (R16). Animals never move the ground.
- **Epochs:** the Wilding runs R4 to R18 at `wilding_step`, until Settled (the animal species count and each one's share of Ranges, `species_settle`) or `wilding_years_max`; it freezes the animal species list. The Present runs R4 to R17.
- **Regions:** far from the observer, Ranges are already coarse; a Region may step them less often (D5).

## Feel targets

- Flying over the opened world, herds are where the grass is and the water is near; you can follow a trail of herds down to a river.
- Hunters are rare beside Grazers (about one Hunter to `hunter_ratio_target` Grazers), and you find them near the herds.
- Grazers on two sides of a wide river look different, in coat or build, and the atlas says why (one species split from the other).
- Grazers in dark forest are darker than Grazers on pale grass (camouflage you can see).
- Over the Present's Years, numbers rise and fall with the Seasons and with each other, and nothing goes extinct in 100 Years on its own.

## Open

All are in [decisions](../decisions.md#fauna-questions-for-michael) F1 to F12, each with Claude's pick, built as the pick until Michael answers.
