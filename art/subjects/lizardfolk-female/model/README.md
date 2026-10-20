# Female lizardfolk cleanup v01

Status: first cleanup for visual review, not approved production art.

Open `lizardfolk-female_v01.blend`; the matching `lizardfolk-female_v01.glb` is the isolated engine candidate. The original Hunyuan mesh and Blender file in `../../lizardfolk-local-hunyuan/` are unchanged. Nothing has been promoted outside art/.

## Result

- 324,684 → **13,348 triangles** (95.9% reduction), below Facet's 20,000 maximum.
- 18 rigid mesh objects and an 18-bone armature: all 15 required humanoid names plus `tail`, `tail.001`, `tail.002`. Each part is bone-parented; no armature deformation modifier or blended weights.
- Approximately **1.81 m tall including horns**, 1.17 m across including the sideways-curled tail, 0.74 m front-to-back. These preserve generated proportions rather than claiming exact adherence to the earlier dimension proposal.
- Feet at Z=0 in Blender, -Y forward, anatomical L on +X. Arms brought down from the generated A-pose toward the contract's idle rest pose.
- Six matte colors: skin `#3D754D`; jaw/throat/horns/claws `#D9C9A0`; fur `#A38761`; hide `#75573D`; pupils `#42484B`; amber `#C18A45`. Flat triangles, no images, UVs or texture maps. Facet adds its own face brightness variation.
- Hanging mane collapsed into rebuilt head/neck anatomy; short shields boolean-unioned into their owning head/torso surfaces. Detached islands removed. Separate eye inserts overlap their sockets. Joint overlap volumes are intentional closed, intersecting geometry inside the rigid parts.
- Preserved swept horns, broad muzzle, expressive amber eyes, cross-wrap vest, fur shoulders, skirt silhouette, claws and curled tail. Fine generated detail was simplified.

## Rig and verification

Use Pose Mode on `FemaleLizardfolk_RIG`. Bone heads are the rotation pivots; all movement is FK. Geometry names follow `bone-mesh`. `validation_v01.json` records each part: zero boundary/non-manifold edges, flat shading and bone parent. `lizardfolk-female_pose-test_v01.png` exercises the right arm/elbow, left leg/knee, head and tail. Rest pose is restored in both saved deliverables. No animation is exported.

`check_export.py` independently reads the GLB and checks names, all humanoid joints, hierarchy, triangle count, material settings, dimensions, grounding, absent textures/UVs/animations/cameras, and absence of skinned mesh nodes. Blender emits an unused skeleton skin table; no mesh references it and there are no joint/weight attributes. `export-check_v01.json` records PASS. This is a Python check against the written contract, not a claim that the Rust tests or in-engine viewer ran.

## Remaining art work

- Clothes are still fused with the source anatomy within each rigid part. This is **not** a removable outfit or a complete naked body underneath. Skirt portions follow their respective pelvis/thigh sections.
- Shoulder and knee seams remain visible in movement. Large combat poses, deep crouches and garment collision still need a manual review; the sample pose is not comprehensive animation approval.
- The generated head is asymmetric and slightly turned. Facial silhouette is retained, with geometric amber inserts replacing the uncolored source eyes. A hand-authored eyelid/cheek pass would improve likeness and softness.
- Facet density varies: fine features and cut caps are denser than the legs. A later retopology pass could approach the procedural human's roughly 5k budget with more deliberate triangle placement.
- No LODs, separate collision proxy, hand grip calibration or interchangeable garment fit have been authored in this cleanup.

## Reproduction

In a Blender session containing the untouched `SM_Female_Hunyuan_Raw_v01`, run `cleanup_v01.py`, then `rig_cleanup_v01.py`, then `deliver_v01.py`. They create a separate scene. They are the construction record for v01; choose new names/paths before another delivered version rather than overwriting this review. Run `check_export.py` with Python + numpy after export.
