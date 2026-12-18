# Growing the authored jungle

[Watch the two trees together](comparison.mp4) · [Coral star](star.mp4) · [Sunlace](vine.mp4) · [Jade crown](tree.mp4) · [After the cut](cut.mp4)

![The same plant after uninterrupted growth and after losing its leader](field-botany_render-recovery_v01.png)

The design goal is to recognize the species at maturity and the *history of this particular plant* in its silhouette. Give an author control over how a plant makes its next leaf, fork or flower. Give the conditions at its growing tips control over where those organs fit and whether the plant can afford them.

## What is working in these films

| Study | How it grows | What to look for |
|---|---|---|
| Coral star · 15 s | A taproot establishes before the first two leaves. A basal rosette unfolds, the stalk rises and a green bud opens in two whorls. | Around 10.6 s the outside petals open first. The center is still developing. |
| Sunlace · 17 s | A searching stem reaches a post, winds around it and extends short holdfasts. The last three flowering shoots open in sequence. | Contact at about 3 s changes the direction of the growing tip. Without the post the same plant sends a low runner and never blooms in this trial. |
| Jade crown · 19 s | A leader adds joints, leaves and resting buds. Older wood thickens. Lateral branches, twigs and terminal leaf clusters develop at different times. | Follow a low branch from its attachment all the way to its own crown. |
| After the cut · 26 s | The same tree loses the top at 9.13 s. Growth resumes from two surviving buds one second later. Both leaders retain the old roots. | The light cut surface remains between the new trunks. The side-by-side film starts six seconds into both runs and holds the uncut tree at maturity. |

**Scope.** These are three authored growth studies derived from the jungle's design language. Coral star and Jade crown reinterpret the pink star and spreading crown. Sunlace introduces a climber. They have their own recipes. The 32 static studies still require individual growth rules. The films are accelerated, silent and illustrative. Growth units do not represent measured days, energy or biological rates.

Each frame advances [a persistent organ graph](plant.mjs). Every axis records its parent, attachment joint, stable ID, points, direction, length, age and buds. Leaves reference a specific joint. A tip extends its current segment, fixes the joint and can initiate a new axis there. Geometry follows the graph. The cut actually deletes the distal subtree and leaves two existing buds available to grow. The illustrated cut is a scripted graph operation. The axes of the replacement trunks have authored divergence angles and length limits.

The [organ recipes](organs.mjs) build solid volumes for the seed, roots, shoots and foliage. The [study mesher](field.mjs) samples signed 8-bit densities and material IDs, and uses Facet's [triangle table](../../../../crates/facet/src/tables.rs), corner ordering, interpolation and material vote. [Offline rendering](render.mjs) adds a cutaway soil backdrop, depth-tested flat lighting, a moving scale and stage labels. The field is sampled anew for each output frame. The soil illustration does not participate in the mesh. The vine's post is included for context.

These are close views at **5 cm for the star, 6.25 cm for the vine and 10 cm for the trees**. The pitch stays fixed within each film. The camera pulls back with growth. The jungle currently runs at 25 cm. The films establish visual targets for the growth model and do not measure the cost of live simulation or preview the shipping Bevy lighting.

## Simulation plan

### 1. Keep a plant's history in a small, persistent graph

Each instance starts with a species recipe, world position, initial reserves, habitat and a deterministic local seed. Store permanent branch points and the few actively growing ends. Attach fine detail to those points with stable IDs. Curves between points can be resampled at any voxel pitch. Track organ age independently of plant age. A young shoot on a centuries-old trunk should still look young.

| Record | Durable state | What it controls |
|---|---|---|
| Root collar | Plant ID, root and shoot connections, stored water and carbon, status | Whether any route remains between roots and buds |
| Segment | Parent joint, endpoints, rest curve, live cross-section, age, wood thickness, local scars | Support, transport, shape and what survives a partial cut |
| Bud | Attachment, direction, role, viability, suppression, activation cost | Which point can sprout next |
| Leaf or cluster | Attachment, unfolded area, orientation, exposure, age | Light income and shading |
| Root tip | Location, reach, water demand, uptake, soil resistance | Water intake and exploration |
| External contact | Host ID, surface location, attachment strength | Support for a climber, independent of water and carbon flow |

The prototype models attachment and tip growth. It uses one reserve per plant and a mean moisture sample. Subtree transport, loss of conducting area, changing soil stores and host failure belong in the engine work below.

### 2. Make a growth step a resource decision

Run the following in fixed simulation steps. The viewer can advance several steps per frame or interpolate the newest segment between steps. A replay records environmental inputs and injuries by step. Rendering speed must leave the result unchanged.

1. **Sense locally.** Sample light from a coarse canopy field at exposed leaves and candidate shoot tips. Query soil water, depth and resistance at active roots. Probe a few nearby positions for obstacles and supports. Start with local functions as in the films. Later adapt the existing [Ground and Living data](../../../../README.md#living-ecosystem) without running the evolving species pipeline.
2. **Share the available water.** Gather all root demands per soil cell before allocating water. Scale requests proportionally when they exceed availability. Subtract only actual uptake. This keeps plant update order from deciding which neighbor wins.
3. **Balance supply.** Accumulate exposed leaf area times light and temperature response, limited by delivered water. Subtract maintenance for living tissue. Save surplus up to a species-specific capacity. While germinating or recovering from leaf loss, spend reserves. A shaded seedling can stall. A completely exhausted stump cannot sprout indefinitely.
4. **Choose work.** Each active tip proposes a short extension, a new organ, thickening or dormancy. Score local candidates by light or moisture gained, path length, crowding and species preferences. Favor the existing direction to avoid jitter. Pay for accepted proposals from the same budget. Recheck collisions before committing each extension. Older established joints stay fixed.
5. **Update transport and appearance.** Sum branch demand toward the collar and distribute supply back through surviving connections. Reduce delivery past damaged segments. Thicken load-bearing wood gradually. Update light and density only inside the old and new bounds of changed organs, plus the neighboring samples needed by meshing.

The author sets an envelope for each strategy. A rosette invests in leaf area before committing to a tall flower. A climber can spend less on rigid wood once attached, search for a replacement host if released, or trail along the ground. A canopy tree suppresses lower buds while a strong leader survives and spends on thicker supporting branches as its crown expands. A shade-tolerant fern could use the same records with a different balance between new fronds and root storage.

### 3. Preserve damage in the destructible field

The most important integration risk is resurrection of carved material. The current [jungle preview](../../../../crates/demo/src/jungle.rs) can deliberately reset edits. [Terrain::refresh](../../../../crates/facet/src/terrain.rs) skips edited chunks. Neither operation on its own can handle a plant continuing to grow alongside a player's excavation.

- Maintain separate contributions for edited terrain, construction and live plant organs. Resolve them into the same final density and material samples used for meshing, raycasts and collision. Keep a spatial index of contributing organs per dirty region. Store ownership only where needed, including overlapping contributors.
- At [sculpt time](../../../../crates/facet/src/query.rs), capture affected sample positions and owners before the brush or loose-piece pass discards them. Intersect the removed volume with each touched segment. Distinguish a scar from complete loss of a path across the stem by checking connected surviving tissue on each side. Keep the wound in the old segment's local coordinates.
- Remove the disconnected graph, release debris once and invalidate shade and supply. A crown touching a neighbor can stay physically lodged while losing its biological connection. A vine touching a host gets support only. A root may pass through soil without turning soil into plant tissue. These distinctions require organ-aware connectivity alongside terrain connectivity.
- Re-evaluate reachable buds. Gate bud release on viable roots, stem continuity, reserve and light. New leaders compete for distinct openings. A cut below every viable bud, prolonged drought or exhausted roots can result in death. Preserve the original wound. New tissue receives new IDs and can grow around it.
- Recompose only dirty samples, including shared chunk borders. Preserve unrelated edits and other plants. Persist the graph, scars, external contacts, resource state and step counter across unloads. Check that a save and reload reproduces the same result after another cut.

### 4. Bring it into Facet in testable slices

| Slice | Build | Acceptance check |
|---|---|---|
| One live tree | Port the organ graph to a small deterministic Rust module. Add an isolated viewer with pause, scrub, fast forward and a root cutaway. Replay from snapshots and inputs. | Different render frame rates give the same joints and organ IDs at a chosen step. Measure sample and triangle counts at 25, 12.5 and 6.25 cm. |
| Player damage | Convert brush edits to segment wounds. Add the local composition and ownership layer. | Graze the bark, sever a fork, cut across a chunk boundary and remove all viable buds. Verify survival, asymmetric recovery or death. Nearby terrain cuts persist. |
| Three strategies | Port the star and vine. Add shared water allocation, a shade grid and explicit host contacts. | Move a light gap, block the path, dry one side of the soil and remove a vine's host. Compare each against the same starting specimen. |
| A mixed clearing | Place small families of authored species in the quieter glade. Update distant plants in batches and remesh only changed, visible regions. | Measure simulation, field updates, meshing, uploads, peak memory and 95th-percentile frame time separately with growth paused and running. Compare identical playbacks against the static grove. |
| Rest of the collection | Give each design an emergence sequence, branching or leaf rules, mature envelope, damage response and a readable juvenile silhouette. | Save a seed-to-maturity film and one adverse-condition replay per species. Review them at eye level among neighbors as well as in isolation. |

**Resolution policy to test.** Keep growth positions in continuous world coordinates. A bud can exist before it occupies a cell. Try local finer samples near the observer where seedlings need them. Keep a consistent world-space wound at every resolution. Include a regression test in which walking away and back never heals a cut, detaches an intact branch or creates a duplicate plant. Until local refinement is validated, use an isolated fine grid for close-ups and measure the coarser-grid silhouette separately.

## Reproduce the studies

From the repository root, run the graph and marching-cubes tests with only Node.js. The films are already rendered.

```powershell
node --test art/subjects/field-botany/growth/plant.test.mjs
```

To render again, use Node.js, the Canvas drawing library and an FFmpeg executable with H.264 support. The recorded runs used Node 24, Canvas 1.2.1 and the Windows Georgia and Segoe UI fonts. This checkout already has the rendering tools under the ignored art tools folder.

```powershell
npm.cmd install --prefix art/.tools/growth-tools --no-audit --no-fund --ignore-scripts @napi-rs/canvas@1.2.1
# Skip this line when ffmpeg is already on PATH.
$env:FFMPEG = (Get-ChildItem art/.tools/growth-tools/imageio_ffmpeg/binaries/ffmpeg*.exe).FullName
node art/subjects/field-botany/growth/render.mjs all
```

Choose `star`, `vine`, `tree` or `cut` in place of `all` for one film. Appending frame numbers exports matching PNG and binary [field samples](../notes.md#reuse-the-fields) into `art/.tools/growth-tools` instead. For example, use the last frame before the cut, the cut itself, and a frame after the new buds have grown.

```powershell
node art/subjects/field-botany/growth/render.mjs cut 218 219 375
```

The side-by-side film is a separate comparison of the two tree exports. To rebuild it with FFmpeg on PATH, run the following inside this directory.

```powershell
ffmpeg -ss 6 -i tree.mp4 -ss 6 -i cut.mp4 -filter_complex "[0:v]tpad=stop_mode=clone:stop_duration=7,scale=1120:700:flags=lanczos[l];[1:v]scale=1120:700:flags=lanczos[r];[l][r]hstack=shortest=1[out]" -map "[out]" -an -c:v libx264 -preset fast -pix_fmt yuv420p -crf 16 -movflags +faststart comparison.mp4
```
