# Local Hunyuan result

## BPT trial, 2026-10-18

Applied BPT to original 128 v04. Local run succeeded in 6m45s with staged encoder/decoder loading, but output hit the 10,000-token limit without EOS and has an incomplete head. 4,742 triangles; not a replacement for the accepted source. See [bpt-trial_v01.md](bpt-trial_v01.md) for setup, validation and comparison files.

## Cleanup pass 2

5-degree limited dissolve from original 128 source: 49,300 triangles, down from pass 1's 61,010 and original 64,912. Bounds and surviving vertices unchanged; no boundary/non-manifold edges introduced. See [cleanup-128_v02.md](cleanup-128_v02.md) for checks and comparison renders. Prior passes preserved.

## Selected 128 source and conservative cleanup

Owner prefers 128. First cleanup uses a 2-degree limited dissolve: 64,912 to 61,010 triangulated faces (6.0% reduction), unchanged bounds and surviving vertex positions, zero boundary/non-manifold edges before and after. See [cleanup-128_v01.md](cleanup-128_v01.md). Saved separately with matched comparisons; await visual evaluation before further simplification.

## 2.1 64 and 32 / 50 trials added 2026-10-17

Both completed from the saved 50-step latent. 64: 15,258 triangles, 1.15s extraction; 32: 3,500 triangles, 0.74s extraction. Silhouettes survive but facial features, clothing edges and digits increasingly merge. See [raw-comparison-21_v06.md](raw-comparison-21_v06.md) for matching-camera review and preserved raw artifacts.

## 2.1 128 / 50 trial added 2026-10-17

Re-extraction at 128 succeeded in 4.38 seconds using the saved 50-step latent. 64,912 triangles; recognizable silhouette but noticeably coarser face, scales and claws than 256. See [raw-comparison-21_v04.md](raw-comparison-21_v04.md) and the versioned comparison sheets. Owner likes 256; it remains the stronger source for cleanup.

## 2.1 256 / 50 trial added 2026-10-17

Successful 256 extraction from the saved 50-step v01 latent: 267,176 triangles, 30.14 seconds extraction only. Preserves the 512 version's overall design with rougher fine edges. See [raw-comparison-21_v03.md](raw-comparison-21_v03.md). This identifies the earlier five-step configuration as the likely problem, rather than 256 resolution alone. Owner prefers 2.1 overall; retain this as a lighter raw source option.

## 2.1 fast trial added 2026-10-17

Owner prefers 2.1's design. Requested 256 / 5 test completed in 50.06 seconds but produced unusable fragmented geometry. See [raw-comparison-21_v02.md](raw-comparison-21_v02.md). Preserve 512 / 50 v01 as the usable 2.1 result; two changed parameters prevent isolating the failure cause.

## 2.1 comparison added 2026-10-17

Hunyuan3D 2.1 completed at 512 / 50 steps in 488.08 seconds using the same cutout and seed. Raw output: 537,981 vertices, 1,075,990 triangles. See [raw-comparison-21_v01.md](raw-comparison-21_v01.md) for performance, reproduction and matching-camera comparisons. The broad muzzle and clothing wrap are useful, but small eyes and a hanging scale mane persist. Mini still has the strongest cute facial proportions of these samples. All original meshes and the prior cleaned asset are preserved.

## Full-model comparison added 2026-10-17

Full Hunyuan3D 2.0 at 512 resolution / 50 steps completed with the same image and seed. See [raw-comparison_v01.md](raw-comparison_v01.md) for the raw comparison, measured performance and visual assessment. Full improves some tail/hand detail but loses the open, cute eye shapes; it is not an overall replacement for Mini from these samples. No cleanup was performed on this new result.

Successful offline generation on RTX 3070 Ti Laptop, 8 GB VRAM, approximately 16 GB system RAM. Five diffusion steps, seed 42, extraction resolution 256, CPU offloading. Cached model loading took 17.11 seconds; generation took 31.35 seconds, excluding export and interpreter/import startup. PyTorch peak allocated GPU memory was 2.41 GiB; this is not total device usage. Results describe one run, not an averaged benchmark.

Raw output: 162,303 vertices, 324,684 triangles. Blender imports the normalized object at approximately 1.43 × 0.82 × 1.99 units; these are not accepted character dimensions. No scale fitting, rigging, texture generation or mesh cleanup was performed. Clothing and anatomy are fused into the generated surface. Horns, fur silhouette, claws and tail read clearly, but facial details are soft and the inferred rear geometry needs review. It does not satisfy Facet's low-poly construction rules yet.

The standalone blend and four neutral geometry renders preserve the imported result. Previous live Blender work was saved in prior-session-preserved.blend before creating the separate trial scene.

## Reproduce

From art in PowerShell:

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/run_hunyuan_trial.py --version v02
```

The runner rejects an existing output filename. It uses only the selected safetensors checkpoint, preserves all caches inside .tools, and adds a components mapping to work around the upstream offloading AttributeError. It does not edit upstream source. The current environment is recorded in requirements-local.txt. CUDA PyTorch wheels came from https://download.pytorch.org/whl/cu124. The weights were downloaded from https://huggingface.co/tencent/Hunyuan3D-2mini.

The model is distributed under Tencent's community license, not a permissive MIT/Apache license. Review the upstream LICENSE before production use or redistribution. This local test does not establish output licensing clearance for the game.


## BPT extended continuation v02
Resumed v01 with a 20,000-token ceiling and clamped learned positions. Natural EOS at 18,052 tokens after 20m42s, but severe head/neck shards and worse topology. NO-SHIP. 5,722 triangles; raw128 remains preferred. See `bpt-continuation_v02.md` and matched v02 review/detail sheets. All prior outputs preserved.


## Simplified base raw128 v07
New cutout v02 sampled with Hunyuan 2.1 at 128/50, seed 42. 39,928 triangles; watertight. Broad chest/hip/shin breaks partly retained, face/ridges softened, tail overly extended backward. No cleanup. See `base-review_v07.md`, `lizardfolk-base_review_v07.png` and `lizardfolk-base_detail_v07.png`. Saved `lizardfolk-base-128-raw_v07.blend` for review.


## Simplified base cleanup v01
2 degree limited dissolve: 39,928 -> 33,352 triangles (-16.47%). Source raw v07 unchanged; sampled surface deviation below 0.8 mm; surviving vertices and bounds unchanged; watertight. Explicit triangulation for rendering/export. See `base-cleanup_v01.md` and matching review/detail sheets.


## Simplified base cleanup v02
5 degree dissolve from original raw v07, same ridge protection: 23,212 triangles (-41.9% from raw; -30.4% from previous cleanup). Surviving coordinates unchanged, max sampled surface deviation ~2.6 mm, watertight. Broader face/torso facets visible; no obvious large silhouette loss in checked views. See `base-cleanup_v02.md` and three-row comparison sheets.


## Simplified base 10/15 degree comparison
10 degrees v03: 14,028 triangles, max sampled difference from 5 degree version 4.81 mm. 15 degrees v04: 8,606 triangles, max sampled difference 22.26 mm; more visible loss around face and limb contours. Both watertight; original source and earlier cleanups preserved. 15 degree ridge protection raised to 15 degrees. Recommended safer base is 10 degrees, pending owner selection. See `base-cleanup-comparison_v04.md` and three-row review/detail images.


## One-shin ridge experiment v01 (2026-10-19)
Fitted two robust front-shin planes from raw v07; inserted their common ridge, projected vertices with bounded blend, then local 10 degree dissolve. Straighter central ridge than dissolve-only; knee/ankle transition roughness remains. 293 moved vertices, max movement 12.77 mm, max sampled surface distance 6.56 mm. Watertight; outside original vertex coordinates unchanged. Whole mesh 39,656 triangles because only one shin was treated. See `shin-ridge_v01.md`, matching comparison and cross-sections. No whole-body application.

## Whole-body ridge trial (2026-10-19)
Raw v07 preserved. Automated connected-plane fitting plus bounded shared-ridge projection and dissolve produced 15,608 triangles (10 degrees, body-ridge v02) and 11,844 triangles (15 degrees, v03). Broad planes improved; uneven joint/neck seams and thin wedges remain. Both exports are watertight with consistent winding and no degenerate faces; neither is a finished rigged/colored asset. See body-ridge-review_v03.md and the matching whole-body/detail comparison sheets.


## Local patch-boundary rebuild (2026-10-19)
Starting from body-ridge v03 (11,844 triangles), selected abdomen, neck, knee, elbow, shoulder and ankle surfaces were locally retopologized. Output lizardfolk-boundary-rebuild_v01 has 11,224 triangles; 10,733 source triangles remain unchanged. Abs and front neck are more orderly, but stitching-perimeter pinches remain. Watertight, consistent winding, no degenerate faces. See boundary-rebuild-review_v01.md and the before/after detail sheet. Still a geometry experiment, not production-ready.


## Marching-cubes grid experiment (2026-10-24)
Restarted from raw v07; art-side port of Facet mesher::march with the current Rust table. SDF grids at 2.5/3.5/5/7 cm yield 15,209/7,670/3,672/1,786 triangles. 3.5 cm best retains hands; 5/7 cm disconnect thin pieces. Engine tiny-triangle rejection leaves small openings in SDF outputs; these are uncorrected research trials, not watertight production assets. Binary 5 cm comparison included. See marching-grid-review_v01.md and lizardfolk-marching-grid_comparison_v01.png. Blender working file stays local.


4 cm follow-up: marching-grid v02 has 2,956 geometric vertices / 5,902 triangles. Same raw source and SDF method, no dissolve. Six tiny triangles skipped by engine threshold; small openings remain. Saved local lizardfolk-marching-grid_v02.blend with result selected and raw reference hidden, plus 040mm_sdf_v02 GLB and previews.


4.5 cm follow-up: marching-grid v03 has 2,322 geometric vertices / 4,625 triangles (21.6% fewer than 4 cm). Same raw source, SDF and zero-anchored grid; no dissolve. QA: consistent winding, zero edges with >2 incident faces, 19 boundary edges, three face-connected pieces (4,593 + 16 + 16 triangles); not watertight. Prior versions preserved. Comparison sheet lizardfolk-marching-grid_comparison_v03.png and local review blend v03 saved.

