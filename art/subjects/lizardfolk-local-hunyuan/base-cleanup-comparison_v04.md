# 5 / 10 / 15 degree dissolve comparison

All candidates start independently from raw v07. Same limited-dissolve method and explicit triangulation before QA, renders and export. No smoothing, remeshing or repositioning of surviving vertices. Prior versions and raw source retained; raw hash verified unchanged.

5 degree baseline protects original edges above 10 degrees. 10 degree candidate also protects edges above 10. 15 degree candidate protects edges above 15, intentionally relaxing ridge protection to permit a genuine 15 degree experiment. Thus the 15 degree comparison changes both dissolve angle and ridge threshold. Boundary dissolution remains disabled.

| Pass | Triangles | Removed vs 5 degree | Max sampled change vs 5 degree | Max sampled change vs raw |
|---|---:|---:|---:|---:|
| 5 degree v02 | 23,212 | - | - | 2.58 mm |
| 10 degree v03 | 14,028 | 39.6% | 4.81 mm | 6.02 mm |
| 15 degree v04 | 8,606 | 62.9% | 22.26 mm | 22.26 mm |

Distances use vertices and triangle centroids in both directions at the current roughly 1.80 m standing height; these are sampled maxima, not continuous Hausdorff guarantees. Flat-shaded GLB splits vertices by normal, so direct export-comparison RMS has a different sample weighting from welded Blender mesh QA. Surviving vertex positions unchanged does not mean the intervening surface is unchanged. Both candidates have zero open/nonmanifold edges or loose vertices in Blender. Both exports independently confirmed watertight after welding split-normal duplicates for inspection only. Exports restricted to the active review scene to exclude unused default-scene objects.

## Visual QA
Inspected matching front/side/back/three-quarter plus face/torso/leg closeups. 10 degrees: silhouette remains close to 5 degrees, cleaner broad chest/abdomen regions, moderate changes in forehead/cheek facets and calf/limb transitions. 15 degrees: noticeably coarser face, brow/eye region and limbs; stronger angular shading and larger triangles on torso/thighs/tail. Main body outline remains recognizable, but subtle contours are lost. No colors or eye geometry added. Existing long tail and rounded source proportions remain.

Recommendation: 10 degrees is the safer detail-preserving base, already below the game triangle cap. 15 degrees is a useful lower-budget candidate if its angular face and body are acceptable, but it sacrifices more geometry; review closeups before selecting it. No candidate chosen on owner's behalf.

PASS as completed comparison experiments. NO-SHIP as finished game assets: no final palette, rigid parts or rig, although both now satisfy the triangle-count cap.

Files: `lizardfolk-base-cleanup_v03.blend/.glb` (10 degrees), `lizardfolk-base-cleanup_v04.blend/.glb` (15 degrees), three-row `lizardfolk-base-cleanup_review_v04.png` and `lizardfolk-base-cleanup_detail_v04.png`. Scripts `cleanup_base_v03.py`, `cleanup_base_v04.py`, `make_base_cleanup_sheet_v04.py`, `compare_cleanup_distances_v04.py`; numeric QA `base-cleanup_v03.json`, `base-cleanup_v04.json`, `base-cleanup-vs5_v04.json`, `base-cleanup-export_v04.json`.
