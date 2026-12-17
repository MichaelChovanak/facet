# Vision

*Reworked 2026-12-17 from Michael's answers (D1 A, D3 observer only, D4 headless, D5 A). Pillars are provisional until he reviews them.*

## Seed

- **Hook:** Start with bare rock, soil, water and sun; come back after a few simulated centuries to forests, meadows and jungles no one placed.
- **Seed mechanic:** *Watching life take the land.* The observer flies over the world, inspects any plant (its species, ancestors, age, what it needs), and moves through its history: the first colonizers, the forest closing in, a new species splitting off by the river.
- **Fantasy:** A world that feels found, not made: every thicket is there for a reason you could dig up.
- **Look and feel:** facet as it is: 3D, low-poly, flat-shaded marching cubes, trees as terrain. Variety reads from a distance (crown shapes, heights, greens, the line where pines give way to broadleaf) and close up (leaf size, bark, flowers).
- **References** (recalled, not researched): forest succession in ecology, for the order life arrives in (pioneers, shrubs, shade-tolerant trees); world-history generators, for simulating long before play; artificial-life and ecosystem simulators, for populations that boom and crash. What's different here: the life is grown into a destructible voxel world, and every plant is a real piece of terrain you could later chop.

## Pillars

1. **From the ground up.** Every living thing grows only where the Ground lets it: light, water, soil and warmth it can measure at its own spot. *Rejects:* placing forests and species by noise patches, the way facet's trees are placed today, even though it's cheap and already looks good.
2. **Variety is grown, not authored** (reworded for D14). Designers author types (Forms: how a plant or creature is built, what it eats, its job), Dials (what can vary) and a small starting palette of variants per type; the Ground sorts them, and inheritance, mutation and splitting grow the rest. Never the final species list. *Rejects:* a hand-made catalog of 40 species placed by hand, even though it would guarantee the look.
3. **Life needs no one.** The ecosystem runs headless, deterministic per seed, with no player and no renderer; rendering only reads its state. *Rejects:* any player intervention for now (D3), and any rule that lives in render code, like leaves that exist only on screen.
4. **Change you can see.** Every Dial shows in a plant's form, size or color. *Rejects:* hidden stat genes (+3% drought resistance with no visible sign), even though they'd make a deeper simulation.

## Non-goals

- Player interaction with life, for now (pillar 3, D3). It comes later; evolution may slow or stop then (D4).
- Fauna until flora produces a varied world (Michael's order).
- Brains, neural nets or learned behavior.
- Simulating chemistry: nutrients, soil chemistry, water tables. The Ground has a few fields, not a model of the earth.
- Continuous growth animation. Plants change in Age steps.

## Loops

*An observer's loops, not a roguelike's.*

| Loop | Length | Observer verbs | Ends when |
|---|---|---|---|
| Moment | seconds | Look at a plant, inspect it (species, ancestry, age, needs), switch a Ground overlay | Curiosity is answered |
| Survey | minutes | Fly a region, compare valleys and slopes, find where one species gives way to another | You leave |
| Era | minutes of real time | Fast-forward or scrub a region's history: colonization, succession, a species splitting | You stop the clock |
| World | per seed | Generate a World history headlessly, Epoch by Epoch (Landform, Shaping, Greening, Wilding), then open the Present | A new seed |

**What "failure" means here:** a world that ends up monotonous (one species everywhere) or bare. Both are bugs in the rules, judged in slice 1's playtest, never prevented by hand.

## Degenerate outcomes

| Outcome | What stops it |
|---|---|
| One super-plant takes over everything | Every Dial has a cost (tall needs water and years, broad leaves need water, many seeds means small seeds), and the Ground varies, so no genome wins everywhere |
| Nothing ever grows on rock or sand | Pioneer Forms with low needs, and Soil that builds up from Litter |
| Species count explodes into noise | A species splits only past `species_distance`, and species under `min_species_pop` merge back or die out |
| The simulation is too slow to run centuries | Plants step once per Season, far regions step coarse (D5), and `headless_target` is an acceptance check |
