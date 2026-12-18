# Field botany · 32 destructible plants

![Hand-arranged planting of solid plants using Facet's 25 cm grid](field-botany_render-garden_v01.png)

This is a **staged planting**. The leaves, flowers, roots, wood and terrain are density samples. Facet's `mesh_chunk` produced the triangles. The preview uses a separate Bevy camera, a warmer palette and a little more ambient fill than the game. The design studies are independent of the Living world's species and placement rules.

## Compare the two plantings

Run `cargo run --release -- --jungle --calm`. The trailhead has two additional trees behind the old reference camera. **Q** fells the nearest tree in view and **E** sleeps until dawn. [Watch the trailhead tree fall in the game](growth/tree-fall.mp4).

**1** frames the reference, **2** walks the inner path, **3** looks over the canopy, **4** walks the trailhead and **5** shows the fall from the side. Right drag to look, use WASD to move and click a stem or leaf to carve it. **F** toggles flight. **R** starts over. **C** switches plantings and restarts at the initial view. For a direct comparison use `--jungle-view 1`.

![The glade from the same camera as the grove](field-botany_render-glade_v02.png)

The original grove uses 85 plants of 28 designs. The glade uses 94 plants of 15 designs. Repeating the same forms in patches makes the path visible. A coral bloom and a hanging fruit draw the eye at different distances. Cooler haze separates the canopy from the foreground. The comparison changes placement, color and atmosphere together.

![At eye height, looking along the path](field-botany_render-eye_v02.png)

## Authoring another generation

See [Growing the authored jungle](growth/README.md) for the isolated growth films, an organ graph prototype and a plan for connecting surviving buds to terrain damage. [Compare the intact tree with its cut counterpart](growth/comparison.mp4).

Design each new species and its relatives explicitly. Keep a recognizable feature across the family, such as a curling leaf or a hanging seed pod, then vary the silhouette and the habitat. Place related plants in groups. Try one strong color accent in each view and check the outline against its neighbors at eye height. Future animals can follow the same approach to family resemblance.

1. Add a numbered study in [plants.mjs](plants.mjs) and raise the default study count. Preserve existing IDs for repeatable comparisons. The sampler turns the authored forms into terrain densities.
2. Add rows of `[study ID, x, z]` in meters to [glade.json](glade.json). Roots sit at y = 0 and snap to the 25 cm grid. The original [grove.json](grove.json) is the reference layout. [glade.txt](glade.txt) maps each material ID to its sRGB hex color.
3. Relaunch the demo. It resamples changed recipes using Node.js. Inspect the silhouette from both sides and cut the stem. Check whether the crown comes away or a neighboring plant holds it up.

## What a smaller flower costs

![The same half-metre plant on progressively finer grids](field-botany_render-pitch_v01.png)

**Left to right**, the same roughly half-meter plant at 25, 12.5, 6.25, 3.125 and 1.5625 cm spacing. Each strip was sampled and meshed separately. The ground changes slightly across the joins. These are true grid trials, not an implementation of mixed-resolution terrain in a single world.

| Spacing | Approx. cells across a 50 cm bloom | Above-ground triangles in the test | What survives |
|---|---:|---:|---|
| 25 cm | 2 | 38 | A green tip |
| 12.5 cm | 4 | 100 | Stem and cap |
| 6.25 cm | 8 | 381 | Color center, outline and base |
| 3.125 cm | 16 | 1,914 | Distinct petals, bent tips and leaf rosette |
| 1.5625 cm | 32 | 8,251 | Finer edges and surface variation |

Counts include triangles at the plant/ground junction with a vertex above 1.8 cm. All five cuts removed the visible top. At 25 cm the brush consumed the whole shoot. At the other spacings, the detached portion yielded 8, 41, 404 and 3,249 debris samples respectively.

**Use 3.125 cm as a close-up target for a 50 cm bloom.** A 25 cm bloom would need about 1.56 cm to retain those same 16 cells. A 10 cm flower would need about 6 mm. Use groups of small flowers as a single silhouette when only a few cells are available. Preserve color contrast between a dark stem, a lighter head and a warm center.

![Decreasing physical size on the stock grid](field-botany_render-scale_v02.png)

Here the grid stays at 25 cm. The striped post is about 1.8 m tall. The same plant appears at full, half, quarter, eighth and sixteenth scale, with the post between the second and third plants. The original has positive samples over a 4 × 4.25 m footprint and up to 3.75 m in height. The last plant disappears. Moving a thin stem by a fraction of a cell can change the result.

## The collection

Within each plate the plants share a scale. Heights give the topmost occupied sample above the root in meters, before surface interpolation. Each row reads from left to right. The names describe the studies and have no effect on the simulation.

**01–04 · Rosettes** — lime spear, flame bromeliad, seafoam paddles, copper tongues. Heights 3, 3.25, 3.25, 3.25 m.

![Rosettes](field-botany_render-01_v01.png)

**05–08 · Giant blooms** — pink star, violet bells, torch ginger, ivory cup. Heights 3.75, 3.5, 4.25, 4 m.

![Giant blooms](field-botany_render-02_v01.png)

**09–12 · Fans and ferns** — fan palm, tree fern, split leaf, fiddleheads. Heights 4.25, 4.5, 3.75, 4.25 m. The open curls survive the grid better than fine leaflets.

![Fans and ferns](field-botany_render-03_v02.png)

**13–16 · Small accents** — new grass, white flower patch, blue rosette, red shoots. Heights 0.75, 0.75, 0.5, 0.75 m. This is the coarse grid's weakest scale. Use these as ground color and rhythm seen in groups.

![Small plants deliberately built on grid points](field-botany_render-04_v01.png)

**17–20 · Water margins** — rushes, raised lily pads, orange goblets, sword leaves. Heights 2.5, 2.5, 2.75, 2.25 m.

![Wetland plants](field-botany_render-05_v01.png)

**21–24 · Focal plants** — bird of paradise, tiered rosette, red pitchers, violet sunburst. Heights 4.25, 4.5, 4, 4.75 m. Keep one bright gesture at a time near a gap in the canopy.

![Showpiece flowers and tiered rosette](field-botany_render-06_v01.png)

**25–28 · Middle layer** — fruit palm, shelf fruit, paddle crown, coral canopy. Heights 7.25, 8.5, 8.25, 8 m.

![Mid-height fruit and flowering trees](field-botany_render-07_v01.png)

**29–32 · Canopy** — spreading crown, blue spire, arch tree, vine palm. Heights 12.75, 11.5, 12, 11.5 m.

![Trees with distinct growth habits](field-botany_render-08_v01.png)

## Why the current world looks empty

In the [current overview](../../style/living-jungle_render-overview_v02.png) and [fine-grid walk](../../style/living-jungle_render-walk_v01.png), bare-looking ochre covers most of the ground. **About 81% of the dry columns are drawn as litter.** On seed 7 after 1,000 years the simulation still hadn't settled. It recorded 33 living species, including 19 flowers. The [founder gallery](../../style/living-jungle_render-gallery_v01.png) shows the shapes before the world sorts them.

| Form | Simulated | Geometry candidates | Kept by Forest |
|---|---:|---:|---:|
| Grass | 254,489 swards | 40,581 tufts | 40,581 |
| Flower | 110,571 | 88,465 | 2,457 |
| Bush | 80 | 52 | 3 |
| Tree | 266,006 | 172,860 | 10,478 |
| Vine | 23 | 23 | 9 |

Measured across all 4,096 regions of the saved Greening on the plant branch at `57764e3`. Compared the simulation, `Living::planted` and `Forest::plants` before chunk meshing or camera visibility. Grass also tints 67,851 of 731,798 columns without surface water. Of the 10,478 accepted trees, 7,849 have spire crowns. Only 537 have a drawn height from 3 to under 10 m. The design's middle layer is missing in the image. Bushes and vines are already scarce in the simulation.

**Three changes worth trying, in order**

1. Preserve a plant where its stem fits, trimming only the clumps that would join its neighbor. The current spacing check compares bounding spheres and includes rivals that are themselves excluded. Test real occupancy near conflicts and maintain an air sample between unrelated plants. Keep overlap in projection. Recheck the cost of doing this on candidate-heavy regions.
2. Give the floor separate damp, cool shade and warmer dry litter colors. Let local shade and moisture choose them. Break up the 2 m grass squares with clusters following actual sward cover. Allow the bank, the clearing and the deep canopy to have visibly different amounts of bare ground.
3. Test the rosettes and the layered fruit tree in one loaded patch first. Use a continuous thick midrib with a folded, tapering solid blade around it. Vary arch, fold and silhouette before hue. Put fruit on measured branch or leaf attachment points. The gallery and walk show detached fruit where a bounding sphere was used as a surface.

## Can a single plant fall?

[Cut results by plant](cuts.csv) cover all 32 designs on the 25 cm grid. The sampler flood-fills from the root through face neighbors denser than Facet's `SLIVER` threshold, removes unanchored fragments, and lifts the supported skin just above that threshold. Each cleaned specimen was loaded into `Terrain` and checked with `drop_floating`. A full-width horizontal `Brush::Remove` box with 17 cm half-height crossed it at 0.5, 0.75 or 1.5 m. All cuts changed the field. No positive plant samples remained more than 20 cm above the cut center. The four smallest plants went entirely into the brush. This tests one root alignment and one cut per design.

[Before cutting](field-botany_render-chop_v01.png) · [Cut with separated crowns](field-botany_render-stump_v01.png) · [Cut with touching crowns](field-botany_render-bridge_v01.png)

The same 3 m wide cut freed 1,751 samples from the center tree with neighbors at ±8.5 m. At ±5.5 m the cut freed zero. The other plants supported the crown through touching samples. Turning off separation globally would recreate this failure. Dense planting needs clearance where surfaces meet, or an explicit rule for which connections can carry weight.

## Reuse the fields

Run `node art/subjects/field-botany/plants.mjs` from the project root. No packages are required. This regenerates the experimental field data, bounds and palette in the ignored `art/.tools/field-botany/` directory. [Plant recipes](plants.mjs) use a [solid field sampler](field.mjs). Only the `--jungle` preview loads these studies.

A study `.field` begins with six little-endian signed 32-bit integers, the minimum x/y/z sample offsets from the root and the x/y/z sample counts. Then come interleaved signed density and unsigned material bytes, x fastest, then z, then y. For 1–32 use 0.25 m spacing. Fields 130–134 use 0.25 m divided by 1, 2, 4, 8 and 16. To preview, union each sample into the ground by greater density, including shared chunk borders. Use the palette's sRGB hex as top color and 86% of it on sides. The sample categories are the existing leaf, bloom and bark IDs. The files are study data, separate from the game's world snapshots.
