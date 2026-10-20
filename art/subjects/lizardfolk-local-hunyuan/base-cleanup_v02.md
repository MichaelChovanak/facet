# Simplified base stronger dissolve v02

5 degree limited dissolve applied independently to untouched raw v07, not cumulatively on the earlier cleanup. Same original ridge protection above 10 degrees, boundary dissolution disabled, no vertex movement or smoothing. Explicit triangulation before measurement, rendering and GLB export.

Raw: 39,928 triangles / 19,962 vertices. Previous 2 degree pass: 33,352 triangles. New 5 degree pass: 23,212 triangles / 11,604 vertices. Removed 16,716 triangles (41.87% of raw); 10,140 fewer than previous pass (30.40%). Intermediate dissolved polygon count 10,609 is not the game triangle count.

Surviving vertex coordinates unchanged. Bounds nearly identical: one depth extremum shifts by 0.0000834 units (0.0834 mm at current scale); all other bounds unchanged. Sampled bidirectional closest-surface distances: max 0.002579 units, RMS source-to-clean 0.0002464, clean-to-source 0.0001255. Thus approximately 2.6 mm maximum sampled surface difference at current roughly 1.80 m height. Vertices and triangle centroids sampled, not a continuous Hausdorff bound or guarantee of perfect silhouette preservation.

Zero boundary, nonmanifold edges and loose vertices in Blender. Export independently confirmed watertight after merging split-normal duplicate positions for inspection only. Source hash unchanged; previous cleanup preserved.

Visual QA: inspected raw/2degree/5degree matched front, side, back, three-quarter and face, torso, leg closeups. No obvious large silhouette loss. Broader triangulation and shading changes visible on chest, face and thighs; original anatomical ridges and tail outline remain recognizable. Surface remains irregular rather than matching the clean planar reference exactly.

PASS as an optimization experiment for review; NO-SHIP as a finished game asset: still 3,212 triangles above the Facet cap and lacks final colors/rig/rigid parts. Stopped at this pass to allow visual evaluation.

Files: `cleanup_base_v02.py`, `lizardfolk-base-cleanup_v02.blend`, `lizardfolk-base-cleanup_v02.glb`, `lizardfolk-base-cleanup_review_v02.png`, `lizardfolk-base-cleanup_detail_v02.png`; QA in `base-cleanup_v02.json`, `base-cleanup-bounds_v02.json`, `base-cleanup-export_v02.json`.
