# Lizardfolk modeler notes

## Prepared Blender skill trial (2026-10-17)
- Installed arjun988/blender-skills in `art/.agents/skills`, pinned to commit `8f778d2405a214b508d4c7d80742be8e43acdd52`. All 94 skill entry points, per-skill supporting files, nine shared references and MIT license are present. Installation provenance is in `.agents/skills/blender-skills-install.json`.
- Suggested active sequence: blender-director and its reference-image-match workflow; creature-artist + character-artist; cartoon-style + stylized-style with Facet's low-poly constraints; blender-modeler; materials; rigging/animation if needed; qa-review.
- Facet rules take priority over generic pack advice: flat triangular faces, solid colors, roughly 5–10 cm character facets, matte materials, primitive-buildable shapes, rigid parts, chunky fur and clothing. Skip texture baking, normal maps, hair cards, cloth simulation and smooth-skin topology prescriptions. Pack polygon budgets are not established Facet engine limits.
- Use current MCP `execute_blender_code` for bpy operations, `get_scene_info` for inspection and `look` for screenshot comparison. The pack's screenshot tool names are generic; do not install or configure a second MCP server. Existing connection verified with Blender 5.2.2 LTS and addon 1.8.0.
- First trial: male furclad lizardfolk at approximately 1.88 m, using the turnaround/concept and the approved request for larger, closer, forward-facing cartoon eyes. Compare front/profile/three-quarter before adding clothing detail. Check 5–15 m readability and joint clearance.
- Preserve existing .blend versions; create a separately named skill-trial version. Start with a written proportion/reference analysis and silhouette blockout, then refine head sockets, muzzle and jaw before clothing. Deliver a .blend and review views; engine export is a separate scope.
- This entry prepares the trial only; installation did not modify the Blender model.

## Blender v04 eye revision (2026-10-17)
- Saved as `lizardfolk_rigged_v04.blend`; v03 preserved.
- Eye and pupil geometry enlarged 40%; eye planes rotated 30 degrees toward front. Socket centers moved from approximately x=±0.122, y=-0.113 to x=±0.089, y=-0.158 m, with a small upward adjustment.
- Socket rims enlarged 28%; brows softened and cheeks adjusted. Added `Lizardfolk_EyeSocketSupport`, a simple faceted sidewall mesh fully weighted to the existing head bone.
- Existing body topology, vertex weights and animation retained. Inspected front and three-quarter close-ups and idle frame 60. Saved at frame 1 with the face framed for review.
- This is a first editable eye-placement pass for owner review; muzzle, jaw, horns and clothing remain outside this revision's scope.

First exploration, not an owner-approved final design. Both outfits belong to the same people. Fire mastery is currently expressed as forging and dragon-inspired armor; biological transformation is undecided.

## Dimensions
All dimensions are full extents, not API half-extents/radii.
- Body: 1.88 m tall; 0.55 m shoulders, 0.30 m torso depth; knight armored width 0.72 m and helmet height approximately 2.0 m.
- Head including snout: 0.24 m wide × 0.28 m high × 0.38 m long; slightly enlarged from current code for friendliness.
- Torso: 0.54 m long. Upper arm 0.30 m, forearm approximately 0.33 m; thigh 0.48 m, knee-to-sole 0.495 m, following human.rs RIG.
- Tail: approximately 1.1 m rearward reach, 0.20 m base diameter tapering to 0.024 m; retain current downward curve.
- Fur mantle: 0.65 m wide × 0.25 m drop, 0.04–0.07 m thickness. Hip panels 0.28 m drop, 0.03 m thick.
- Spear: 2.2 m overall, 0.04 m shaft diameter, 0.30 × 0.12 × 0.05 m head. Visual target, not a proposed combat reach change.

## Palette
Six base colors per outfit, shared to unify the people:
- #3D754D skin (existing default lizard skin, rounded to hex).
- #D9C9A0 belly, horns and claws.
- #A38761 tawny fur (STYLE palm-bark color reused).
- #75573D hide and spear shaft (STYLE bark).
- #42484B stone spear head, knight armor, pupils.
- #C18A45 eyes and knight bronze-colored trim.
Matte throughout. Face jitter approximately ±5%. No painted scale or fur textures.

## Breakdown and clothing construction
- Torso/limbs: limb profiles on existing rigid human parts, no individually modeled scales.
- Skull: blob; snout: flattened 6-sided prism; jaw: band. Horns: 5-sided tapered prisms. Eyes: small solid inserts.
- Belly scutes: 4–6 broad bands/cuboids, not dozens of scales.
- Tail: existing connected prism chain, rigid as one mesh on pelvis joint.
- Fur mantle: thick band around upper torso plus ONLY 5–7 broad wedge lobes, each roughly 0.08–0.12 m wide. Attach to torso; stop short of upper-arm motion. Fur is read by outline, not hair.
- Chest strap and belt: solid bands. Hide skirt: 3–4 stiff overlapping bands attached to pelvis, clear above knees; split rear panels around tail. No hanging strings or cloth simulation.
- Cuffs: short 6-sided prisms/bands attached to forearms.
- Knight helmet: bands around brow and skull, open snout, horn exits, blunt crest aligned with dorsal ridge.
- Knight shoulders: one broad swept-back band per upper arm, clear neck and torso; avoid towering spikes.
- Breastplate/backplate: broad bands attached to torso; hip plates attached to pelvis. Three broad belly-like armor plates are a possible next refinement; v01 images leave the belly exposed.
- Gauntlet cuffs follow forearms, greaves follow shins; claws/toes remain exposed. No separate finger rig required.
- Spears: 6-sided prism shaft, thick collar, band/cuboid wedge blade; hand attachment uses existing weapon system.

## Joints
Reuse head, torso, pelvis, shoulders, elbows, hips and knees. Current tail pivots behind pelvis at approximately (0, -0.04, 0.1) relative to pelvis. Keep tail exit unobstructed.
Armor never bridges an elbow or knee. Test shoulder elevation, spear grip, claw pose and crouch before fixing plate dimensions. No new rig is assumed.

## Must keep
1. Long snout, swept horns, pale belly and visible tail identify both outfits.
2. Furclad clothing leaves hands and feet visibly clawed; broad fur and hide silhouettes feel approachable.
3. Knights echo the same shapes through broad matte plates and an upright, composed stance.

## Seed variation
Existing skin families (green, teal, olive, rust), modest horn length and crest height, mantle coverage, fur tone, hide panel outline, trim coverage. Do not randomize away joint clearance or species silhouette. Spearless furclad inhabitants use the same outfit.

## Review / next refinement
- Generated images are concepts, not engine renders; exact dimensions and geometry above take precedence.
- The turnaround includes all requested view labels, but its front and side poses are slightly rotated; do not trace them as exact orthographic coordinates. Human silhouettes are intended as 1.8 m but lack numeric labels.
- Fur has too many small points; simplify to the specified large lobes. Some shading looks smooth; implement actual flat normals and solid face colors.
- Knight authority is moderate in v01. A stronger next pass could emphasize a heavier brow, full scute breastplate and more deliberate shoulder shape without enlarging the anatomy.
- Concept terrain/tree facets are too coarse compared with the existing environment; backdrop is mood context only. Forge architecture and incidental fire are not environment asset specifications.

