# Male head refinement v02

The skull is smaller and tapers toward the rear. Upper eyelids now project from the face and partially cover the eye apertures. The pale cheeks and jaw are a continuous region of the skull mesh, with a second band of faces rounding the underside; the separate overlapping jaw has been removed. Horns and crest remain deferred as requested.

The comparison sheet shows the reference, v01 and v02. Both model rows use the same cameras, lighting and crop. Reference crops are illustrative rather than calibrated overlays.

The result is closer in cheek continuity and rear skull size, but is still a draft. The brow remains too angular, the eyes too graphic, and the snout too rectangular. The pale cheek transition in profile ends too abruptly behind the eye. The neck is also proportionally long compared with the reference. These should be corrected before treating the head as the anatomical source for other assets.

Validation: 460 triangles across eight meshes; all flat shaded. Zero nonmanifold edges, zero-area faces or loose vertices in the basic mesh audit. This does not establish freedom from all self-intersections. The head/neck remain separate rigid parts. See validation_v02.json for per-object results.

Files: lizardfolk-head-trial_v02.blend, parameters_v02.json, four versioned camera renders, comparison_v02 sheet and build_head.py. The previous construction script is preserved as build_head_v01.py, and the v01 blend remains intact. The current build script recreates the face only; decorative helper code is still an unvalidated draft.
