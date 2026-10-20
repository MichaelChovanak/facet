# Local boundary rebuild — v01, 2026-10-19

Source: `lizardfolk-body-ridge_v03.glb` (11,844 triangles), preserved. Output: `lizardfolk-boundary-rebuild_v01.blend/.glb` (11,224 triangles).

## Scope and result

Replaced selected front-facing regions on the abdomen, neck, both knees, elbows, shoulders and ankles. Removed 1,111 old triangles and inserted 491 new ones, retaining 10,733 source triangles unchanged. Total reduction: 620 triangles (5.23%). The original head, hands, tail and most of the silhouette are unchanged.

The abdomen and front neck show more regular facets and fewer small crater triangles. Joint improvements are more modest. Pinched/sliver geometry remains along some stitching perimeters and on untouched side/back surfaces. This is a useful local-retopology trial, not a complete reconstruction of all body ridges. The regular abdomen grid is visibly more orderly than the intended irregular hand-cut style and should be evaluated before extending the method.

## Method

`rebuild_boundaries_v01.py` loads the 11,844-triangle export and welds coincident vertices created by flat-normal export. Manually selected anatomical windows define the patches. Selection cracks and enclosed islands are absorbed so each patch has a single continuous perimeter. Original perimeter vertices and edges stay fixed, preserving a watertight connection to untouched geometry.

A harmonic disk parameterization avoids overlapping 2D projections at the old crater seams. Interior surface controls follow 3–4.5 cm anatomical rows; their depth is estimated with local weighted plane fits and limited to 8 mm from the sampled source depth. Constrained triangulation retains the perimeter and replaces the patch interior connectivity. The parameterization is temporary calculation data; no UVs or textures are exported. No global dissolve is applied.

The final interior edge layout is a constrained triangulation, not a guarantee that every edge follows the intersection of two exact planes. The patch perimeter itself is preserved rather than straightened. This intentionally limits silhouette changes but leaves some old boundary defects.

## Verification

Blender: zero boundary edges, non-manifold edges or loose vertices. Export: one geometry and one watertight component, consistent winding, finite coordinates, zero degenerate faces. Actual exported triangle count is 11,224. Geometry remains flat shaded.

Nearest-surface samples (vertices and triangle centroids): before-to-after maximum 14.75 mm, RMS 1.07 mm; after-to-before maximum 17.31 mm, RMS 0.57 mm. These are sampled distances, not exact Hausdorff bounds. The new interpolated surfaces can differ by more than the 8 mm control-depth limit, especially where old crater geometry was removed. Self-intersections have not been exhaustively tested.

Matched views are in `lizardfolk-boundary-rebuild_details_v01.png` (neck, abs, knees) and `lizardfolk-boundary-rebuild_comparison_v01.png` (whole body). Inspected abdomen, neck, knees, front, side and three-quarter views. The detailed sheets expose remaining pinching; no smooth normals hide defects.

## Reproduce

Run `.tools/hunyuan-env/Scripts/python.exe subjects/lizardfolk-local-hunyuan/rebuild_boundaries_v01.py`, then Blender in background with `build_boundary_review_v01.py`. The latter refuses to overwrite an existing review blend. Generate sheets and export audit with `make_boundary_review_v01.py`. Python dependencies include numpy, scipy, trimesh, triangle and Pillow; Triangle is installed only in the existing art-local environment.

## QA verdict

NO-SHIP as a finished Facet asset. Suitable for geometry review. The triangle budget passes, but patch transitions still need artistic cleanup; the asset remains unrigged, unsplit, uncolored and in the source coordinate placement. This trial does not change the subject's production status.
