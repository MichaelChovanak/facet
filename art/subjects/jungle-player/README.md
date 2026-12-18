# A human player for Sun Gate Island

## Review the models in Facet

Double-click [Play Facet.cmd](<Play Facet.cmd>) on Windows. Press **1** to see the pair. Click inside the game to look around, **WASD** to walk, **F** to fly and **Esc** to release the mouse. Close the game window to return to the menu. **Q** exits the menu.

| Key | View | What to look for |
| --- | --- | --- |
| 1 | [Both in the plant gallery](jungle-player_render-lineup_v01.png) | Walk back to compare the scarf and hat against foliage. |
| 2 / 3 | Runner / Gatherer | Approach the faces and walk around each outfit. |
| 4 | [Rear view](jungle-player_render-rear_v01.png) | Check the split scarf ends, leaf folds and basket strap. |
| 5 / 6 | [Runner](jungle-player_render-runner-motion_v01.png) / [Gatherer](jungle-player_render-gatherer-motion_v01.png) arm test | Facet rotates the upper arms. Watch the shoulders as the hands lift. |
| 7 | Both on open ground | Compare silhouettes without foliage. |
| 8 | [Both at 10 m](jungle-player_render-10m_v01.png) | Compare the hat and hair at gameplay distance. See also [5 m](jungle-player_render-5m_v01.png) and [15 m](jungle-player_render-15m_v01.png). |

The gallery uses the game's own GLB loader, lighting, controls and HUD. The Core timer can briefly display a reset message after about three minutes. The gallery stays open. The two figures are display models. The controllable avatar and the island walk camera are unchanged.

![The two Blender exports in the Facet plant gallery](jungle-player_render-lineup_v01.png)

## Exported geometry

![Studio view rendered by loading the two GLBs in Blender](jungle-player_model-pair_v01.png)

| Model | Triangles | Height incl. headwear or hair | Files |
| --- | ---: | ---: | --- |
| Coral Runner | 4,714 | 2.051 m | [GLB](../coral-runner/model/coral-runner.glb) · [Notes and views](../coral-runner/notes.md) |
| Canopy Gatherer | 5,500 | 1.975 m | [GLB](../canopy-gatherer/model/canopy-gatherer.glb) · [Notes and views](../canopy-gatherer/notes.md) |

Both use the same 15 bone names and six matte colors each. The [build notes](notes.md) cover reimport tests, local Blender files and the remaining first-person work.

## Original designs

The Runner's scarf has the two blunt points of a Coral Star petal. You can see that shape from behind, then recognize the same fold and color on the right wrist when you pick up a tool.

![From left to right, Coral Runner, Canopy Gatherer and Sun Gate Keeper](jungle-player_variants_v01.png)

| Design | What carries across the two cameras | Design intent |
| --- | --- | --- |
| A · Coral Runner | High puff, two scarf ends and a single vermilion cuff. The ivory shirt keeps the torso visible where the trousers blend into deep shade. | Tuck the knot behind the right shoulder. Keep the two ends separated when the arm swings up. |
| B · Canopy Gatherer | The notched hat is the clearest distant silhouette. Paired honey cuffs echo its folded brim. | Keep the brim wide at the sides and shallow at the back so the camera can see over it. Keep the basket close to the hip. |
| C · Sun Gate Keeper | The open ring quotes the arch. From behind, the ivory diagonal across plum carries more of the design. | Move the gold rim toward the wrist. The first-person crop loses most of the ring accent near the elbow. |

The outfits can share a skeleton. Hair, complexion and build can vary independently of which outfit we choose.

## On the path

![The three designs approaching through the shade of the glade](jungle-player_concept-glade_v01.png)

Look at the three figures at the size they appear here. The hat still reads as a shape, the scarf reads as a color, and the clasp is already a small dot. I'd spend extra geometry on the brim and the scarf folds before adding any engraving to the clasp.

![The three figures walking away toward the gate](jungle-player_concept_v01.png)

## What the player sees

The rows follow the same order from top to bottom. The coral cuff draws the eye to the tool hand. The paired yellow cuffs give both hands equal weight. The dark bracers leave the most attention on the trail.

![First-person comparison of the three forearm treatments](jungle-player_detail-first-person_v01.png)

## Form and fit

![Front, side, rear and three-quarter views of each design](jungle-player_turnaround_v01.png)

These are generated concept studies. The backgrounds use the glade and Sun Gate game captures as references. The camera positions, clothing clearances and scale figures here are illustrative. The [build notes](notes.md) give the measurements and camera checks for both models.
