# BPT continuation experiment v02

## Plan and scope
Resume the saved v01 10,000-token sequence using the same saved point-cloud conditioning of the native Hunyuan 2.1 128/50 mesh. Generate at most 20,000 total tokens; stop naturally on EOS if produced. Geometry-only research trial for Facet, not a game-ready asset. Target game budget remains 20,000 triangles, matte flat colors, rigid bone parts; materials and rigging are outside this experiment.

## Method
Runner: `../../tools/continue_bpt_trial.py`.
Load the official checkpoint strictly with its original 10,000 learned absolute positions, then extend the table to 20,000 by repeating its final row. Original rows 0..9999 are exactly preserved. No checkpoint or upstream source is modified. The saved 10,000 tokens are supplied as the prompt; full attention history is reconstructed, not discarded. Saved point-cloud conditioning is reused exactly. Temperature 0.5, top-k 50, top-p 0.95. Continuation RNG is reset to seed 42 because the original RNG state was not saved; this is not a bitwise continuation of the original random stream.

The extension is untrained. Repeated positional embeddings may cause artifacts or repetition, so EOS alone is not sufficient evidence of usable geometry. Preserve original tokens and all earlier meshes. Check token-prefix identity, EOS, topology, and matched front/side/back/three-quarter and face/hand renders against raw128. Apply only the same upstream mesh postprocessing as v01, with the same inverse normalization. No artistic cleanup.

## Results
Natural EOS after 18,052 non-padding tokens (8,052 added), below the 20,000 ceiling. Original 10,000-token prefix verified identical. Continuation took 1,241.95 seconds (20m42s); PyTorch peak allocated 4.52 GiB. Device-wide memory reached about 7.9 GB during the run; that includes reserved memory and other processes and is not equivalent to PyTorch allocated memory. Generation slowed from about 25 to 2.3 tokens/sec. No allocation error occurred.

Final export: 2,840 vertices / 5,722 triangles. Original v01: 2,411 vertices / 4,742 triangles. Raw128: 32,458 vertices / 64,912 triangles.

## QA verdict: NO-SHIP
Generation finished, but geometry is unusable. Matching-camera front, side, back, three-quarter, face and hand renders show large thin shards and overlapping surfaces around the head and neck, corrupted horns/crest, and incomplete fingers. The body/tail retains its recognizable silhouette from the preserved prefix. Do not replace the preferred raw128 or earlier cleanup assets with this output.

Topology worsened: 634 boundary edges and 282 edges incident to more than two faces, versus 92 and 2 in v01. Not watertight. Natural EOS is not evidence of a complete, valid surface. Extending positions by clamping did not solve the reconstruction problem.

Files: `lizardfolk-128-bpt_v02.glb`, `bpt-codes_v02.pt`, `lizardfolk-128-bpt-comparison_v02.blend`, `lizardfolk-128-bpt_review_v02.png`, `lizardfolk-128-bpt_detail_v02.png`, `bpt-benchmark_v02.json`, `bpt-validation_v02.json`. Rebuild matching previews with `compare_bpt_v02.py`, then `make_bpt_sheet_v02.py`; validate with `validate_bpt_v02.py`.

Recommended next experiment: reconstruct smaller separate regions within the trained token limit, or test a different full-body seed. Other embedding-extension methods remain untested; this result only rejects this clamped extension for this saved prefix. No further generation performed.
