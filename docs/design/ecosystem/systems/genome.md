# Genome

*Drafted 2026-12-17 by the flora build, on Michael's go-ahead to draft the specs and build on them; every rule is provisional until he reviews it. One system per file. Rules are numbered (`genome R3`). Capitalized terms are in the [glossary](../glossary.md). Numbers are tuning names from [tuning.md](../tuning.md).*

**Owns:** what an organism inherits, how it varies, when a lineage becomes a new Species, and what a Species is called. The mechanics (rules 1 to 10) don't depend on what the organism is: plants use them now, animals in the Wilding. Each kind of organism adds its own section of Dials ([Plant Dials](#plant-dials)).
**Serves pillars:** 2 (variety is grown), 4 (change you can see).
**Slice:** 1 (plants). The Wilding adds an animal section.

## Rules

### Genomes and Dials

1. A **Genome** is one value per Dial of its organism's kind, each 0 to 1. Every organism has its own Genome; a Species is not a stored genome but the organisms that carry its id.
2. Every **Dial** has a visible effect and a cost (pillar 4, C2). A Dial with no cost may exist only if its effect is purely visible (a marker that drifts and lets lineages be told apart); it is named as such.
3. A Dial's effect and cost are curves of its value, defined in the kind's section and scaled by tuning names, never in code.

### Inheritance

4. A newborn's Genome comes from a **mother** and, where one exists, a **mate**: a living member of the mother's Species within `mate_range` of her. Each Dial is taken from the mother or the mate, at even odds, Dial by Dial (O45). With no mate in range, the newborn takes the mother's Genome (selfing). (For animals the mate is a partner they meet; the word is the same.)
5. Organisms of different Species never mate. That is what a split means (D2): once apart, two Species can no longer cross-pollinate (plants) or interbreed (animals).
6. **Mutation** runs only in an Epoch that evolves (the Greening, later the Wilding; epochs R6): each Dial of each newborn changes, with chance `mutation_rate`, by a random amount from a normal spread of width `mutation_size`, and is clamped to 0..1. In the Present a newborn takes its parents' Dials (R4) with no Mutation.

### Species

7. The **distance** between two Genomes is the root of the mean squared difference of their Dials. A Species' **centre** is the mean Genome of its living members.
8. **Splitting (D2):** every `species_check` Years, each Species with at least 2 × `min_species_pop` members is divided in two by Genome (two-means: start from the member farthest from the centre and the member farthest from that one, then assign and re-centre `split_rounds` times). If the two groups' centres are more than `species_distance` apart and each has at least `min_species_pop` members, the smaller group becomes a new Species whose parent is the old one. Its members stop mating with the old Species at once (R5).
9. A Species dies out when its last member dies. Species never merge back: two Species whose centres drift together stay apart, because they can't mate.
10. Every Species has a stable **name**, made once from the world seed and its id (two or three generated syllables, then its Form or kind: "Tamberi pine"), its parent, the Year it split off, and its centre at that Year (its **look**, shown in lists and the atlas). Founders' Species are named the same way.

## Plant Dials

*Every Form has the same ten Dials; the Form decides what each one looks like and the size of its effects ([Flora](flora.md) Forms table and R26). The first five have a benefit and a cost; the last five are markers that only change the look (R2), so they drift freely and lineages grow apart visibly (D16). The scale names are in tuning.*

| Dial | 0 means | 1 means | Visible as | Benefit | Cost |
|---|---|---|---|---|---|
| `stature` | short | tall | Height at maturity: `max_height` × (`stature_min` + `stature` × (1 − `stature_min`) × 2), so 0.5 is the Form's own size | A taller crown overtops neighbours for Light | Takes longer to mature (`mature_years` scaled the same way) and needs more water (+`stature_water` × `stature`) |
| `leaf` | small, narrow leaves | large, broad leaves | Size of leaf clumps, needle cones and fronds; grass blade colour shade | Needs less Light: light need × (1 − `leaf_shade` × `leaf`); a denser crown that shades rivals more | Needs more water (+`leaf_water` × `leaf`) and tolerates a narrower Warmth range (× (1 + `leaf_warmth` × (0.5 − `leaf`))) |
| `wax` | bright green | waxy blue-grey | Leaf colour tone (one of `tones` steps) | Needs less water: water need × (1 − `wax_water` × `wax`) | Grows slower: growth × (1 − `wax_growth` × `wax`) |
| `seed` | many small seeds | few large seeds | Size and number of fruits, cones or nuts on the crown | Large: a seedling has a reserve that lifts its Light and Soil factors by `seed_reserve` × `seed` while it is a seedling | Fewer seeds: count × (1 + `seed_count_spread` × (0.5 − `seed`) × 2) and a shorter throw: range × (1.5 − `seed`) |
| `bloom` | one hue | another hue | Colour of flowers and fruit (one of `bloom_hues`) | none (a marker, R2) | none |
| `hue` | one leaf colour | another | Leaf and grass colour (one of `leaf_hues`: yellow-green through deep and blue greens to bronze, red and purple) | none (a marker) | none |
| `crown` | spire | column | Crown shape: Tree spire, dome, umbrella, fronded column; Bush mound, rosette, fronds; Flower flat, round or spiked heads | none (a marker) | none |
| `branching` | sparse | dense | How many limbs, stems, stalks or blades | none (a marker) | none |
| `droop` | up-swept | weeping | Angle of limbs and blades, nodding flowers, hanging Vine strands | none (a marker) | none |
| `bark` | pale | dark | Bark and stem colour (one of `bark_tones`) | none (a marker) | none |

## State

| Field | Type | Belongs to | Notes |
|---|---|---|---|
| dials | list of float 0..1 | organism | One per Dial of its kind |
| species | id | organism | |
| name | text | Species | R10, never changes |
| parent | Species id or none | Species | none for founders |
| born_year | int | Species | Year of the split |
| look | list of float | Species | Centre at the split (R10) |
| members, centre | int, list of float | Species | Recomputed every `species_check` Years |

## Observer input

- Inspecting a plant shows its Species name, its parent Species chain back to the founder, and its Dials as words ("tall, broad-leaved, waxy, large-seeded").
- The headless report and the viewer list every Species that ever lived: name, Form, parent, Years alive, members at the end, and its look.

## Edge cases

- When a Species has fewer than 2 × `min_species_pop` members, then it is not checked for a split.
- When a split's two groups are both exactly the same size, then the group without the old Species' first-listed member becomes the new Species (a fixed rule, for determinism).
- When a mutated Dial would leave 0..1, then it is clamped.
- When a mate is searched for and several are in range, then one is picked at random from them (seeded).
- When the Present starts, then no Species ever splits or appears again (epochs R6); a Species may still die out.

## Interactions

- **Flora:** owns births (seeds) and deaths; asks Genome for a newborn's Dials (R4, R6) and reads every Dial's effect.
- **Epochs:** the Greening runs R6 and R8; its Settled measure counts Species (epochs R3). The Present runs R4 without R6.
- **Fauna (later):** adds an animal Dials section and uses R1 to R10 as they are.

## Feel targets

- After a few centuries, two valleys' populations of the same founder look visibly different (taller, bluer, bigger fruit), and some have split into named Species.
- Species names are pronounceable and never change once seen.

## Open

See [decisions](../decisions.md#open) O19 to O31 and O40 to O43 for every question raised while drafting this, each with the fallback built.
