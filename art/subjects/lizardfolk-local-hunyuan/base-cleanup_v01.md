# Simplified base conservative cleanup v01

Source: raw `lizardfolk-female_geometry_21_v07.glb`, Hunyuan 2.1 128/50 from simplified reference v02. Source hash verified unchanged.

Method: BMesh limited dissolve at 2 degrees; boundary dissolution disabled. Original edges above 10 degrees marked sharp and SHARP delimiters honored along with material/seam/UV delimiters. No smoothing, repositioning, remeshing or collapse decimation. Explicit triangulation before QA, rendering and export ensures counts and appearance represent the actual exported triangles. Flat shading and identical cameras/light for before and after.

## Results
39,928 -> 33,352 triangles: 6,576 removed (16.47%). Vertices: 19,962 -> 16,674. Intermediate dissolved polygon count 21,817 is NOT the exported triangle count. Surviving vertices and bounds unchanged.

Sampled bidirectional nearest-surface differences: max 0.000767 units (below 0.8 mm at the current approximately 1.80 m standing height). RMS source-to-clean 0.0000519 units, clean-to-source 0.0000309. Vertices and triangle centroids sampled, not a continuous Hausdorff guarantee. Retriangulating nearly planar areas can change the surface slightly despite unchanged surviving vertices.

Zero boundary/non-manifold edges or loose vertices in Blender. Export independently verified watertight, 33,352 triangles after welding duplicate positions for inspection only. GLB has 100,014 split-normal vertices; welded topological count is 16,674. No welding changes saved to the export.

## Visual QA
Inspected front/side/back/three-quarter and face/torso/leg closeups. No obvious silhouette loss in these views; chest ledge, muzzle, shin transitions and tail silhouette remain recognizable. Minor tessellation/shading differences on broad surfaces. Original rounded face and long tail preserved.

PASS as a conservative cleanup trial for owner review. NO-SHIP as a final Facet asset: still exceeds the 20k triangle cap and lacks final palette, rigid part separation and rig. No further reduction performed.

Files: `cleanup_base_v01.py` rebuilds the experiment; `lizardfolk-base-cleanup_v01.blend` contains before/after (after visible); `lizardfolk-base-cleanup_v01.glb` is cleaned geometry only; `lizardfolk-base-cleanup_review_v01.png` and `lizardfolk-base-cleanup_detail_v01.png` are comparison sheets. Numeric QA in `base-cleanup_v01.json`, `base-cleanup-bounds_v01.json`, `base-cleanup-export_v01.json`.
