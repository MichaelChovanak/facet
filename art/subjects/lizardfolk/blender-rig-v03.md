# Modular lizardfolk rig v03

Open `lizardfolk_rigged_v03.blend`. Earlier v01/v02 models are unchanged.

## Fixes
- Lowered both pairs of horns into the skull and added overlapping green sockets.
- Rebuilt the nape scales as thick wedges with buried roots, weighted with the neck/head.
- Rebuilt the open anatomical left hand with an opposed thumb; corrected the gripping thumb to green flesh with an ivory claw. Bone names use anatomical sides: +X is left, -X is right (the character faces -Y).
- Curved and subdivided the pale belly plates onto the body surface to eliminate the flat plate gaps and subsequent clipping.

## Modular clothes
- `01 • BODY`: one full body mesh, including horns, eyes, claws and tail.
- `02 • OUTFIT`: independent mantle, skirt, harness, left cuff and right cuff meshes.
- `03 • EQUIPMENT`: separate spear.
- `00 • RIG`: one shared armature, 32 bones.

Hide collection 02 to remove the outfit, or choose the **Body Only** view layer. That view layer also hides the spear and is disabled for batch rendering. Switch back to **Dressed • Furclad** for the dressed model.

Replacement garments should use an Armature modifier targeting `Lizardfolk_RIG` and vertex groups matching its bone names. Mantle/skirt bones provide optional secondary motion; rigid armor can use chest/pelvis weights. The body remains present under the outfit.

## Idle animation
Press Space in Blender to play **frames 1–120 at 24 fps**: a five-second idle with breathing, a subtle head glance, wrist motion, tail sway and garment motion. Frame 121 duplicates frame 1; animation curves also cycle.

The clothing motion is bone-driven, not cloth simulation. This is an initial deformation test, without IK, finger controls or extreme-pose validation.

## Checks
- Every bound mesh had normalized vertex weights and no unweighted vertices.
- Evaluated body vertices at frames 1 and 121 matched within floating-point tolerance.
- Fully foot-weighted vertices stayed fixed at the midpoint.
- Inspected dressed motion samples and the undressed body from front, side and back.
- Final belly plates were checked in the studio render after reprojection.

`rig_furclad_v03.py` builds the initial modular rig from v02; `finish_rig_v03.py` adds view layers, cycles and embedded usage instructions. The saved blend includes the later belly reprojection correction, so use it as the authoritative finished artifact.
