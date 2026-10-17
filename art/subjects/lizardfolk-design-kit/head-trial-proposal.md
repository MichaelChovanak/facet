# Male lizardfolk head — Blender skill trial proposal v01

Status: proposal only. No modeling performed for this request.

## Reference lock
Owner feedback: prefers the male head in the new close-up sheet; the assembled clothing view retains an older male face.
Authoritative facial reference: TOP ROW (male) of lizardfolk-design-kit_detail-head_v01.png.
The clothing sheet remains a garment reference only. Its head, the earlier male references, and Blender v03/v04 must not influence the new facial proportions. The female row is not the trial target.
Front + three-quarter establish facial identity and expression; profile establishes muzzle/jaw depth; top is a secondary width/orientation check. These are generated views, not an internally exact orthographic blueprint. Resolve contradictions into one plausible volume and document compromises; never change the model for individual cameras.

## Trial brief
- Subject: one adult male lizardfolk head, including short neck base, single horn pair, crest, eyes, closed mouth and small teeth.
- Purpose: test reference fidelity, expression and procedural editability before body/clothing work.
- Style: new headshot's warm, alert cartoon appeal, interpreted through Facet's flat matte geometry.
- Dimensions: proposed skull envelope 0.25 m wide × 0.29 m high × 0.34 m front-to-back, excluding horns/crest/neck. Scale the reference proportionally first; revise these draft dimensions if they materially conflict with the approved face.
- Materials: skin #3D754D, pale jaw/horns/teeth #D9C9A0, amber #C18A45, dark pupil/mouth #42484B. Optional darker green is derived from the skin family. Roughness 1.0; no image textures, normal maps, glossy highlights or smooth shading.
- Working geometry budget: aim 400–800 evaluated triangles, ceiling 1,200 for this head trial. This is a proposed trial budget, not an engine limit. Allocate finer faces to eyelids and muzzle turns; do not subdivide all surfaces to match tiny eye features.
- Output: standalone editable .blend and rendered comparison sheets; no rig, blinking, body, clothing, engine export or animation.
- Geometry construction: custom low-sided meshes through bpy/bmesh, compatible with Facet's blobs, prisms, bands and limb profiles. No text-to-3D service, automatic texture generation, high-resolution sculpt or decimate-first workflow.
- Coordinates: meters; +Z up, -Y forward; root at neck attachment. Keep a named neck landmark for later body fit.

## Skills and responsibilities
| Skill | Use in this trial |
|---|---|
| blender-director + reference-image-match guide | Reference analysis, scope, milestone checks, gap tracking |
| creature-artist + character-artist | Reptile skull volumes, integrated eye sockets, cheek/jaw relationships |
| cartoon-style | Large expressive eyes, readable closed-mouth expression, broad shape hierarchy |
| blender-modeler | Symmetric coarse mesh construction, editable components and cleanup |
| materials + lookdev | Flat palette, consistent lighting, shape visibility across views |
| qa-review | Evidence-based reference comparison and explicit unresolved gaps |

Read relevant skill instructions at execution time. Facet rules override generic smooth normals, realistic skin, texture baking and deforming-face loop prescriptions. The skull is static for this trial, so blink/lip-sync topology is unnecessary. Skills are applied sequentially by the modeling agent; this proposal does not require separate subagents.

## 1. Analyze and establish comparison views
Create a reference-analysis record before Blender operations:
- Identify skull outline, eye opening width/height, eye-center spacing, brow angle, muzzle projection, jaw thickness, mouth corners, horn roots/tips and crest height.
- Record normalized relationships against skull width/height; distinguish measured image ratios from inferred depth. The earlier 0.13 m eye-center spacing is a tuning guess, not a constraint that overrules the chosen image.
- Isolate the four male view regions without repainting or generatively revising them. Retain original source alongside them.
- Establish front/profile/top orthographic cameras plus one three-quarter reference camera. Match crop/scale using skull landmarks, not changing head geometry to compensate for framing.
- Use a uniform light-neutral backdrop, upper-left key and soft fill, no rim light, blur or cinematic grading. Lock view transforms and lighting after comparison setup.

Checkpoint evidence: reference analysis, camera layout and landmark ratios. No claim of an exact four-view reconstruction.

## 2. Block primary head volumes
Build skull, full muzzle, lower jaw, cheek masses, neck stub and simple placeholder eye openings. Keep bilateral symmetry.
Use a small connected cage for forehead → sockets → cheeks → muzzle bridge. A loose pile of intersecting blobs is acceptable as a temporary massing aid, not the finished face.
Maintain a rounded blunt snout with clear depth; avoid the old model's long thin wedge.

Checkpoint A: gray and silhouette front/profile/three-quarter renders beside the references.
Pass when cranial width, muzzle projection, cheek volume and jaw thickness read like the chosen male face. Defer decorative features if these miss.

## 3. Establish the eyes and expression
Model upper/lower eyelid borders into the surrounding face. Place separate low-poly amber inserts and dark elongated pupils within those sockets.
Set eye size, spacing and forward-facing angle together. Check a front-to-profile orbit: both eyes readable from front; far eye naturally occludes as head turns; no eye backs or rims protrude as floating buttons.
Brow should be confident and attentive, not angry. Preserve the reference's generous eye aperture and full lower cheek.
Do not replicate painted eyeliner or glossy catchlights; use solid eyelid geometry and matte colors. Preserve the expression as closely as these constraints allow.

Checkpoint B (most important): matched front and three-quarter close-ups plus profile.
Pass when the face reads as the new male reference before horns and crest are present. This is the recommended first owner-review delivery; it is a product milestone, not a tool permission requirement.

## 4. Complete identity and materials
Add one horn pair, green crest, nostril geometry, clean mostly closed mouth seam and at most one small tooth per side.
Keep horn/crest forms faithful to the new head sheet rather than importing earlier large fins. Back-of-head and neck underside are inferred; mark them as such.
Apply the limited palette and flat normals. Use slight face-color variation only after the main planes work, so noise cannot hide shape defects.

Checkpoint C: four comparison views and a plain shaded orbit. No floating intersections, extra horn pair, thin needle details, distracting facial seams or material tricks concealing geometry.

## 5. Compare, correct and validate
For each iteration, list at most five gaps, ordered:
1. Head/muzzle silhouette.
2. Eye size, spacing, embedding and expression.
3. Cheek/brow/jaw continuity.
4. Horn/crest and mouth landmarks.
5. Facet distribution and color.

Change one related feature group at a time, then re-render all affected views. Keep versioned checkpoints. Allow up to three focused refinement passes per review batch; if the identity still misses, deliver the honest gap list and reassess the construction instead of decorating further.

Rate ten categories Match / Close / Miss: framing, skull proportions, muzzle profile, jaw/cheeks, eye size/spacing, eye embedding, expression, horns/crest, flat facet treatment, palette/lighting.
Target at least 8/10 Match or Close, with NO Miss in skull/muzzle, eyes or expression. A score cannot compensate for a visibly wrong face.

Technical checks: evaluated triangle count, flat normals, symmetry where intended, no loose vertices or zero-area faces, no visible open seams, correct material roughness, no image-texture dependency, named components and transforms.
Solid parts should be closed; any intentional neck attachment opening must be documented. Separate intersecting eyes/horns need not become a single watertight union.

Distance checks: render the same head at fixed 60-degree horizontal FOV and 1920-pixel width at 5, 10 and 15 m; no auto-framing. Assess species silhouette and face color grouping, not tiny pupils at 15 m. This is a screening test pending the actual game camera.

## Scene and deliverables
Create a separate head-trial scene/file; preserve the current full-body model and unsaved work. Inspect/save a safe version before changing the live scene, and do not clear the existing scene.
Collections: COL_Reference, COL_Blockout, COL_Head, COL_Review.
Objects: SM_Head_Skull, SM_Head_Jaw, SM_Eye_L/R, SM_Pupil_L/R, SM_Horn_L/R, SM_Crest, EMPTY_NeckAttach. Socket/lid geometry belongs to the skull assembly. Use linked/mirrored components where appropriate.
Expose a small set of meaningful shape controls in the modeling script: skull width/height, muzzle length/depth, eye size/spacing/angle, brow height/slope, jaw depth and horn sweep. Local refinements remain possible; parameters must not force the face into generic primitives.
Save the construction/edit script and shape parameters under art with the .blend for reproducibility. Avoid a monolithic script that rebuilds the entire character for each eye adjustment.
Suggested new subject folder: subjects/lizardfolk-head-trial/. Use versioned .blend, front/profile/three-quarter/top PNGs, comparison sheet, and a short match report. Names and versions are selected after checking existing files.

## Success for the experiment
A recognizable match to the new male head in multiple fixed views, with an editable shape system and clear evidence of how each correction improved the match.
Once the owner accepts the head, it can become the anatomical source for later clothing/body references. Updating the assembled clothing sheet to use the accepted head is a later consistency task.

