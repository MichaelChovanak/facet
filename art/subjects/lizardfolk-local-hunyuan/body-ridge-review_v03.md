# Whole-body plane/ridge trial — 2026-10-19

Source: `lizardfolk-female_geometry_21_v07.glb`, unchanged (39,928 triangles).

## Results

| Candidate | Triangles | Removed from raw |
|---|---:|---:|
| Raw v07 | 39,928 | 0% |
| Existing dissolve-only 10 degrees | 14,028 | 64.9% |
| Whole-body fit + 10 degrees, body-ridge v02 | 15,608 | 60.9% |
| Whole-body fit + 15 degrees, body-ridge v03 | 11,844 | 70.3% |

Review v03 first for the lower triangle count; v02 retains more small surface changes. This is an experimental geometry asset, not a rigged or colored game-ready character. Both remain below the 20,000-triangle contract ceiling, but this does not yet achieve deliberately authored 5–10 cm facets throughout.

## Method and reproduction

Run `fit_body_ridges_v02.py` with the local Hunyuan Python environment, then run `build_body_ridges_v02.py` or `build_body_ridges_v03.py` with background Blender. Build scripts refuse to overwrite their existing review blend. Each starts from the raw source. The v03 build intentionally reuses v02 plane fits and changes only the dissolve threshold.

Area-weighted, filtered face normals identify connected candidate surface patches. Robust plane fitting and adjacent-compatible-patch merging leave 544 accepted planes covering 97.7% of faces. Shared vertices are projected toward incident-plane intersections with an SVD cutoff for unstable nearly parallel planes. Movement is capped at 12 mm for the body, 4 mm for face/feet, and 3 mm for hands. Face-collapse/orientation checks back off unsafe movements locally. The mesh is then dissolved, with steep edges protected, and explicitly triangulated for actual exported counts.

Unlike the hand-selected shin experiment, this automatically infers patches and uses existing shared vertices; it does not insert a bespoke ridge line through every patch boundary. It is therefore an approximation, and inferred planes are not necessarily the intended reference planes. No smoothing of the source vertices is used in patch detection.

## Visual findings

Broader, flatter chest/shoulder/thigh/shin surfaces read more clearly than dissolve alone. Some thin wedges, uneven patch junctions, and noisy joint/neck seams remain. The automatic shin boundary is less clean than the earlier manually fitted single-shin demonstration. Simply increasing the dissolve angle will not remove all these defects. A further improvement should explicitly rebuild selected patch boundaries and junctions, rather than just increase dissolve or displacement limits.

Ridge correction alone does not guarantee a lower triangle count: at the same 10-degree dissolve it retains more triangles than dissolve-only, because inferred patch boundaries and backed-off regions introduce extra angles. The 15-degree candidate removes additional triangles while keeping the broader fitted planes.

## Validation

Both exported GLBs contain one geometry, finite vertices, zero degenerate triangles, consistent winding, and one watertight component after welding coincident vertices split by flat normals. Blender reports zero boundary/non-manifold edges and no loose vertices. Self-intersection testing was not performed.

v03 sampled nearest-surface errors relative to raw: raw-to-output max 6.92 mm / RMS 1.17 mm; output-to-raw max 11.93 mm / RMS 1.21 mm. These are vertex and triangle-centroid samples, not a Hausdorff bound. Actual fitted vertex displacement before dissolve: maximum 12 mm, RMS 2.76 mm. 2,808 vertices required safety backoff.

Comparison sheets use identical cameras, scale, lighting and flat shading; no materials or textures hide geometric changes. Gray is diagnostic display shading. Outputs preserve the raw coordinate transform and remain unsplit, unrigged research meshes.

Artifacts: `lizardfolk-body-ridge_comparison_v03.png`, `lizardfolk-body-ridge_details_v03.png`; `lizardfolk-body-ridge_v02.blend/.glb` and `lizardfolk-body-ridge_v03.blend/.glb`. First-pass v01 is retained for provenance, but v02/v03 supersede it for review.
