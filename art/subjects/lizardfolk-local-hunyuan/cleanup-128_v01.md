# 128-resolution conservative cleanup, pass 1

Owner selected the 128-resolution 2.1 result. Source: `lizardfolk-female_geometry_21_v04.glb`. Applied Blender BMesh limited dissolve at 2 degrees on a separate mesh copy, with boundary dissolve disabled and material/seam/sharp/UV delimiters. No smoothing, collapse decimation, remeshing, rescaling or component removal. Original preserved in the comparison scene and source file.

| Metric | Before | After |
|---|---|---|
| Vertices | 32,458 | 30,507 |
| Editable polygons | 64,912 | 46,942 |
| Triangulated faces | 64,912 | 61,010 |
| Boundary edges | 0 | 0 |
| Non-manifold edges | 0 | 0 |
| Loose vertices | 0 | 0 |

Actual triangle reduction: 6.0%. Polygon reduction is larger because triangles have become quads/ngons; those polygons triangulate again for rendering/export. All surviving vertex positions exactly match source coordinates. Bounding box unchanged. Bidirectional nearest-surface checks sampled every vertex and triangle centroid: maximum 0.000590 source units (about 0.030% of character height), RMS at most 0.0000324 units. This is sampled evidence, not an exhaustive Hausdorff bound. Re-triangulating nearly coplanar regions can change the surface slightly without moving surviving vertices.

Matched front, side, back, three-quarter, face and hand renders show no obvious silhouette or feature loss. Some internal facet lines change, as expected from merging faces. Stop here for owner evaluation before increasing the threshold. Existing disconnected pieces and fused clothing/anatomy remain; this is a geometry experiment, not production rig/material/UV approval.

Deliverables: `lizardfolk-128-cleanup_v01.blend` (before hidden, after visible), `lizardfolk-128-cleanup_v01.glb` (cleaned object only), full-body and detail comparison PNGs, `cleanup-128_v01.json` numeric audit. Reproduction script: `cleanup_128_v01.py`; it uses versioned fixed output names, so copy to a new version before rerunning.
