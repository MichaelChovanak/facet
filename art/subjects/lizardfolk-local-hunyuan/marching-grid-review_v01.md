# Marching-cubes grid trials — 2026-10-24

Source: simplified, unclothed raw Hunyuan 2.1 / 128 / 50-step model `lizardfolk-female_geometry_21_v07.glb`. Original SHA256 unchanged: 58baa7c8677b36d87064923ac62354c09ce49e98ec08e3f60de76530203df8c5. No previous dissolve, plane fit or boundary rebuild contributes to these outputs.

## Method

`marching_grid_v01.py` reads Facet's current `crates/facet/src/tables.rs` and ports the geometric logic of `mesher::march`: same corner/edge numbering, positive-inside cases, linear zero crossing, reversed table winding, and cross-product-squared < 1e-14 rejection. It is a Python port, not execution of the Rust engine; floating-point calculations are not guaranteed bit-identical. No engine source was edited. The geometry uses Blender coordinates with vertical Z; cubic cells are axis aligned with a common zero-world grid anchor and two-cell padding. There is no smoothing or dissolve.

Ray parity against the source triangle surface classifies every grid sample as inside/outside. All sampled ray lines had even crossing counts. Unsigned nearest-surface distances from the Blender BVH receive positive signs inside and negative outside. A separate binary +/-1 density variant demonstrates strict occupancy sampling. Signed distances give more accurate edge-crossing placement; binary values always place crossings at edge midpoints.

The new output vertices lie along grid edges. They are not a subset of the original mesh vertices, nor are they all located at grid corners. The grid's sample count is distinct from mesh vertex count.

## Results

| Grid spacing | Shared geometric vertices | Exported triangles | Boundary edges | Face-connected pieces |
|---|---:|---:|---:|---:|
| Raw | 19,962 | 39,928 | 0 | 1 |
| 2.5 cm SDF | 7,622 | 15,209 | 89 | 1 |
| 3.5 cm SDF | 3,850 | 7,670 | 72 | 1 |
| 5 cm SDF | 1,846 | 3,672 | 14 | 3 |
| 7 cm SDF | 900 | 1,786 | 6 | 3 |
| 5 cm binary | 1,846 | 3,680 | 0 | 3 |

The engine emits three unshared render vertices per triangle for flat shading; the shared geometric vertex counts above are not engine GPU vertex counts. Grid sampling and extraction took approximately 3.0, 1.3, 0.55 and 0.26 seconds respectively, excluding rendering/export and setup.

## Visual evaluation

3.5 cm is the most promising starting point for retaining the character while visibly reducing geometry (80.8% fewer triangles). 2.5 cm preserves more facial/hand shape. 5 cm gives bold larger facets, but thin hand connections disappear and pieces detach. At 7 cm loss is substantial, including a separated hand region and simplified face. Signed-distance sampling preserves contours much better than binary occupancy, whose repetitive stepped/diagonal shapes are pronounced at the same spacing.

This does not reconstruct exact artist-designed planes or sharp ridges: marching cubes samples the existing surface and imposes a grid-based triangulation. Grid spacing and grid alignment both affect small details; only spacing was varied here, with a fixed world grid anchor.

## QA verdict: NO-SHIP; useful comparison experiment

All variants have consistent winding and no edges shared by more than two faces. SDF outputs are NOT watertight: retaining the engine's near-degenerate-triangle rejection omits 31, 26, 8 and 2 triangles respectively and leaves small boundary openings. At 5 and 7 cm there is also genuine disconnected geometry from undersampling thin features. The binary output is watertight per component but has three components. None of these defects were silently filled or deleted. Surface self-intersection testing was not performed. The 5 cm SDF variant retains one unused geometric vertex following triangle rejection.

Next refinement should address the tiny-triangle handling in the art-side experiment and, separately, use finer sampling around hands/face or rebuild them separately. No proposal to edit the Rust mesher is implemented here. Models are unrigged, uncolored research assets with the original source placement.

## Artifacts

- `lizardfolk-marching-grid_comparison_v01.png`: raw and four grid spacings, matching front/three-quarter views.
- `lizardfolk-marching-grid_details_v01.png`: face, torso and leg closeups.
- `lizardfolk-marching-grid_binary_v01.png`: 5 cm signed-distance vs binary.
- `lizardfolk-marching-grid_v01.blend`: all variants; local working file only, never commit.
- `lizardfolk-marching-grid-<spacing>mm_<sdf|binary>_v01.glb`: individual exports.
- `marching-grid-report_v01.json`, `marching-grid-qa_v01.json`, `marching-grid-export-qa_v01.json`: measurements and provenance.
- Build with background Blender using `marching_grid_v01.py`; it refuses to overwrite the review blend. Run `make_marching_grid_review_v01.py` with the art-local Python environment for sheets and topology audit. No network access or new ML generation is needed.
