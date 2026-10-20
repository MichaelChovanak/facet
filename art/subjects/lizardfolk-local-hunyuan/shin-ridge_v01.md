# One-shin plane and ridge reconstruction experiment

2026-10-19. Source: untouched simplified Hunyuan raw128 v07. Only the negative-X shin (character right under Facet axes) is treated. Compare raw, locally dissolved, and plane/ridge-corrected then locally dissolved geometry. This is not a whole-character cleanup. Original source hash verified unchanged.

## Method
1. Manually constrain front shin patches in Blender coordinates, height z -0.69..-0.53 m. Select two patch interiors by face-normal azimuth (-155..-105 degrees and -85..-35 degrees), exclude steep vertical normals and back/other-leg geometry.
2. Fit y = ax + bz + c for each using triangle area weights and soft-L1 robust regression (1.5 mm loss scale). 132 / 128 source triangles; y residual RMS 2.29 / 2.22 mm. Plane equations saved in `shin-planes_v01.json`. These are an inferred local design, not known ground-truth planes.
3. Insert shared vertices along the intersection of those fitted planes by bisecting patch triangles. Evaluate the convex envelope max(plane A, plane B) and move front vertices in Y onto it.
4. Blend influence across x -0.27..-0.115 and z -0.725..-0.495, full vertical influence z -0.675..-0.55, with additional rearward falloff. Cap target Y correction at 15 mm before blending. Keep original vertices outside the selected patch fixed. This deliberately leaves knee/ankle/sides as transition bands.
5. Apply a local 10 degree dissolve to eligible interior patch edges; protect edges above 10 degrees and inserted ridge edges. Triangulate before rendering/export. Baseline uses the same local dissolve on raw geometry without plane fitting. Unlike earlier full-body 10 degree cleanup, this baseline only touches the shin.

## Results and validation
293 vertices moved; 39 ridge cut vertices inserted before dissolve. Maximum vertex movement 12.77 mm. 39 target corrections hit the pre-blend 15 mm cap (mostly transition candidates); do not assume all influenced vertices are exactly planar. 100 vertices received full uncapped plane projection; maximum pre-dissolve plane residual approximately 0.00019 mm. Original vertices outside the selected patch unchanged.

Whole mesh triangles: raw 39,928; local dissolve 39,666; correction plus local dissolve 39,656. Whole-body budget remains high because the rest is untouched. In a fixed shin bounding box: raw 1,103, dissolve 841, corrected 831 triangles. Most improvement is surface quality, not further triangle savings. In a tighter core centroid box: 133 / 31 / 12 triangles; these are spatial counts, not tracked identical face sets.

Sampled local surface distance to raw: dissolve maximum 1.58 mm; corrected bidirectional maximum 6.56 mm. Vertex movement and closest-surface distance are different measures. Samples include vertices and triangle centers, not a continuous Hausdorff bound. Sampled core y-distance to the fitted envelope improves from a 10.42 mm worst centroid residual in raw/dissolve to 4.51 mm corrected; this box includes triangles spanning blend boundaries, so it is not a strict interior plane-fit error.

Final Blender and exported GLB: watertight, consistent winding on exported mesh, no boundary/nonmanifold edges or zero-area faces found. This does not certify global absence of self-intersection. Export contains only the corrected character and one review scene is saved separately.

## Visual QA
Inspected front, oblique, side and body views. The central shin ridge becomes visibly straighter and the two adjoining faces read as broad surfaces. Dissolve-only retains a jagged/dipped ridge and irregular triangulation; correction visibly addresses that. Cross-sections at z -0.57, -0.61, -0.65 confirm a sharper common corner in the geometry. Residual roughness and small angular transitions remain near the knee, ankle and lateral blend boundaries, which were intentionally constrained. Whole-body proportions remain visually unchanged except for the local shin surface.

PASS as a local proof of concept, pending owner approval. NO-SHIP as a finished asset: local experimental shaping, unfinished transition bands, no final palette/rig/rigid parts, and whole model still above 20k. Next refinement would address transition boundaries or identify further intended planes; do not apply globally without reviewing the inferred plane layout.

## Files and reproducibility
- `fit_shin_planes_v01.py`: robust fits in art-local Hunyuan Python (SciPy).
- `build_shin_ridge_v01.py`: Blender correction, matched views, QA and export.
- `inspect_shin_ridge_v01.py`: exports analysis arrays and spatial metrics.
- `make_shin_sheet_v01.py`: renders comparison sheet.
- `plot_shin_sections_v01.py`: geometric cross-section figure; matplotlib 3.11.2 installed in art-local Hunyuan environment. Set MPLCONFIGDIR to art/.tools/matplotlib-cache.
- `lizardfolk-shin-ridge_v01.blend`: raw, local dissolve, corrected objects; corrected visible.
- `lizardfolk-shin-ridge_v01.glb`: corrected character with other regions untouched.
- `lizardfolk-shin-ridge_comparison_v01.png`: matching raw / dissolve / corrected closeups.
- `lizardfolk-shin-ridge_sections_v01.png`: measured section curves.
- `shin-ridge-validation_v01.json`, `shin-core-validation_v01.json`, `shin-export-validation_v01.json`: numeric reports.
