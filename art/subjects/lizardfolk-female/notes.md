# Female lizardfolk modeler notes

Initial art exploration, pending owner feedback. Use ../lizardfolk/notes.md for shared construction and existing-rig context.

## Dimensions
Full extents in meters, not primitive half-extents.
- Anatomical height 1.78; horn tips approximately 1.85. Shoulder width 0.47, torso depth 0.27, hip width 0.39. Knight shoulder armor width 0.61.
- Head including shorter muzzle: 0.24 wide × 0.26 high × 0.30 long. Horns 0.10–0.14 long. Eyes approximately 0.035 across.
- Tail: 1.05 rearward reach, base diameter 0.18 tapering to 0.024.
- Existing human rig scaled approximately 0.95: upper arm 0.285, forearm 0.31, thigh 0.456, knee-to-sole 0.47. Retain human-like knees and existing foot joints.
- Collar 0.52 wide × 0.16 drop, 0.04 thick. Vest 0.46 high. Four hip panels 0.25–0.30 drop, 0.03 thick, clear knees.
- Spear 2.1 overall, shaft 0.04 diameter, head approximately 0.28 × 0.11 × 0.05.

## Palette
Shared six-color family with male references:
- #3D754D skin.
- #D9C9A0 belly, horns and claws.
- #A38761 fur (STYLE palm-bark).
- #75573D hide and wood (STYLE bark).
- #42484B stone, armor and pupils.
- #C18A45 amber eyes and matte bronze trim.
Face variation ±5%; no texture maps or smooth shading. Concept light makes colors appear yellower; use hex values.

## Breakdown
- Head: blob skull plus short flattened 6-sided prism muzzle, band jaw. Gentler brow and larger solid eye inserts. No hair or individual scales.
- Body: existing limb profiles with adult proportions. Do not depend on exaggerated waist/hips to identify the design.
- Fur collar: one thick band and six broad blunt wedge lobes. Attach to torso; no simulated fur.
- Wrap vest: torso band with one broad overlapping diagonal front panel; solid brown surfaces, not painted seams.
- Belt: band. Four flared hide panels: separate thick bands anchored to pelvis, split at sides and tail root, stop above knees.
- Cuffs: short prisms. Hands/feet and horns: existing chunky prism construction.
- Knight: open brow helmet, compact shoulder bands, continuous chest plate and three charcoal abdomen plates. Flared hip armor repeats the vest outfit's panel outline. Simple gauntlet cuffs and greaves leave claws exposed.
- Tail: existing rigid connected prism chain on pelvis pivot. Spear: prism shaft, band blade, solid collar.

## Joints
Existing head/torso/pelvis and limb joints; tail at rear pelvis. Collar and vest follow torso, hip panels follow pelvis, shoulder armor follows upper arms, cuffs follow forearms, greaves follow shins. Leave clearance for crouch, shoulder elevation, spear grip and claw strikes. Do not bridge elbows or knees with armor.

## Must keep
1. Shorter rounded snout, gentle brow and larger amber eyes give an approachable adult face.
2. Compact collar plus wrap vest and flared split panels distinguish the clothing from the male mantle design.
3. Both outfits retain horns, crest, tail and natural claws; knight reads composed and capable.

## Variation
Skin families shared with males; collar shade, blunt horn shape, panel proportions and mantle coverage. Clothing choices need not be exclusive by gender.

## Visual review / limitations
- Both images inspected. These are concepts, not exact orthographic coordinates or engine renders.
- Turnaround front and side views are still partly rotated; use written dimensions. Figure scaling is approximate.
- Concept knight abdomen coverage supersedes the exposed pale gap on turnaround: build continuous CHARCOAL abdomen armor.
- Simplify excess collar tips and skirt layers to the counts above. Some face shading is smoother than engine style; implement flat normals.
- Concept leg proportions and narrow waist are stylized: retain the existing rig and written proportions. Do not introduce digitigrade joints based on the image.
- Background trees and terrain are illustrative and have oversized facets; use existing environment geometry.

