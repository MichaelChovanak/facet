# Blender furclad study v01

Built from the upper row of `lizardfolk_turnaround_v01.png` and the furclad figures in `lizardfolk_concept_v01.png`. The owner explicitly prioritized matching the reference over engine primitive restrictions and allowed the pictured clothing.

- File: `lizardfolk_furclad_v01.blend`; active scene: Lizardfolk • Furclad reference v01. The earlier cube scene is retained separately.
- Preview: `lizardfolk_blender-study_v02.png`. Version 01 is retained as an earlier iteration.
- Approximately 1.9 m head height, 1.98 m horn height, 2.24 m spear; Blender Z is up and -Y is forward.
- Custom ring-profile meshes, shaped muzzle and jaw, swept horns, amber eyes, pale belly plates, layered mantle and hide panels, cuffs, clawed extremities and curved tail.
- Original six-color palette plus a darker green for crests and facial recesses; matte materials, flat normals, subtle face-color variation, no textures.
- Separate editable parts parented to `Lizardfolk_Furclad_v01`. No armature, skinning, animation or game export yet. Clothing and body overlap as a concept assembly rather than a welded production mesh.
- First study, not an exact match: fur layering, anatomical transitions and hand shapes need further sculptural refinement. The knight variant is not included.
- `build_furclad_v01.py` creates the initial study and refuses to overwrite an existing blend. `refine_furclad_v01.py` records the mantle pass. The saved blend also contains final scute reshaping and increased cuff clearance performed interactively.
