# Cleanup pass 2: 5-degree limited dissolve

Applied directly to the original 128-resolution v04 GLB, preserving v01 cleanup and the source. Same limited-dissolve settings as pass 1 except the angle increased from 2 to 5 degrees. No smoothing or collapse decimation.

Triangle counts: original 64,912; pass 1 61,010; pass 2 49,300. This removes another 11,710 triangles (19.2% relative to pass 1), for 24.1% reduction from the source. Editable polygons: 28,535; vertices: 24,652. Export verified to contain exactly one mesh and 49,300 triangles.

All surviving vertex coordinates and bounds remain unchanged. Boundary edges, non-manifold edges and loose vertices remain zero. Bidirectional vertex/triangle-centroid surface sampling reports maximum deviation 0.002246 source units, about 0.114% of character height; RMS at most 0.000171 units. This is sampled deviation, not an exhaustive bound.

Matching-camera front, side, back, three-quarter, face and hand renders retain the recognizable silhouette and features. Internal face divisions and facet shading change visibly in closeups, with larger planar regions on the muzzle, neck and limbs. No obvious feature loss in these views. This is a suitable next review checkpoint before increasing the angle further.

Files: `lizardfolk-128-cleanup_v02.blend` contains original hidden and new pass visible; matching GLB contains cleaned mesh only. `lizardfolk-128-cleanup_review_v02.png` and `lizardfolk-128-cleanup_detail_v02.png` compare original above / pass 2 below. Audit in `cleanup-128_v02.json`. Reproduction script `cleanup_128_v02.py` uses fixed versioned outputs: assign a new version before rerunning. Existing fused garments and disconnected pieces remain unchanged in scope; this is not rigging or production approval.
