# Full Hunyuan3D 2.0 vs Mini Turbo: raw female comparison

2026-10-17. Geometry-only experiment; neither output was cleaned, decimated, recolored, rigged, resized or aligned for this comparison. The previous cleaned Mini model is not used here.

## Controlled inputs

Same `../lizardfolk-female/lizardfolk-female_cutout_v01.png` RGBA reference (1024 × 1536), seed 42, guidance 5, decoder query chunk size 4000, FP16 weights, model CPU offloading, RTX 3070 Ti Laptop 8 GB. Input SHA-256: `f71d1a4bb3164f7ede0e00d3762649786d2e073103a1a023e970f5582e67f85d`.

All views use matching orthographic cameras, framing, gray Workbench display and lighting. Generated geometry and imported normals were left untouched. The unseen rear is an inference, not a matchable reference view.

| | Mini Turbo | Full 2.0 |
|---|---:|---:|
| Checkpoint | hunyuan3d-dit-v2-mini-turbo | hunyuan3d-dit-v2-0 |
| Sampling steps | 5 | 50 |
| Extraction resolution | 256 | 512 |
| Generation time | 31.35 s | 321.88 s (5m 22s) |
| Peak PyTorch allocated GPU memory | 2.41 GiB | 2.46 GiB |
| Raw exported vertices | 162,303 | 517,623 |
| Raw exported triangles | 324,684 | 1,035,268 |

Times exclude interpreter startup and export. Full's separate download/loading phase took 92.16 s, including approximately 64 s downloading its 4.93 GB checkpoint. Mini's earlier 17.11 s loading time was cached, so these loading times are not directly comparable. GPU allocation is not total GPU usage and does not measure system RAM. The full run succeeded with offloading on the existing approximately 16 GB RAM laptop.

Blender imported 1,035,258 full-model triangles, ten fewer than the GLB's index count; this is importer handling, not an authored cleanup. The original exported GLB is preserved as the raw authority. `raw-comparison_v01.json` records imported counts and bounds; the benchmark JSON files record generator counts.

## Visual assessment

- **Face: Mini preferred.** Mini retains large, open eye sockets, a broader cheek/muzzle relationship and a friendlier expression closer to the reference. Full narrows/recesses the eyes and has a more elongated, less expressive facial read. The stronger crest does not compensate for the lost eye proportions.
- **Tail: Full is promising.** It produces a larger, thicker sweep closer to the reference's substantial tail, with more continuous scale relief. It also changes overall front-to-back depth, so the outputs are not identical silhouettes at different densities.
- **Hands: Full has more distinct, slender fingers.** Mini has chunkier merged forms. Full still needs anatomical checking; higher density alone does not make the hands rig-ready.
- **Clothing: mixed, with Mini's broad shapes easier to read.** Both keep the wrap top, shoulder fur and pointed skirt. Full smooths several trim transitions and does not recover a separate body/outfit assembly.
- **Nape scales: unresolved in both.** Both infer an extended hanging mane across the upper back, rather than the short body-attached scale treatment we want. More polygons do not solve that design interpretation.

**Recommendation:** Keep Mini as the stronger facial/design baseline from these two runs. Full is a useful alternative for tail and hand shape, but is not an overall replacement: approximately 3.19× the triangles and 10.27× the generation time did not improve the key cute facial proportions. This is one sample per setup; model, sampler and extraction resolution all changed, so the comparison does not isolate the cause. If a controlled follow-up is desired, Mini at 512 would separate extraction resolution from model choice.

## Files

- `lizardfolk-female_geometry_full_v01.glb`: untouched full output.
- `lizardfolk-female_geometry_v01.glb`: preserved original Mini output.
- `lizardfolk-raw-comparison_v01.blend`: both imported raw models in one separate scene; Full visible, Mini hidden. Toggle visibility to inspect either.
- `lizardfolk-raw-comparison_review_v01.png`: Mini top, Full bottom; front, side, back and three-quarter.
- `lizardfolk-raw-comparison_detail_v01.png`: same row order; face and hand close-ups.
- `benchmark_full_v01.json`: measured full run.

Reproduce with a new version to preserve this result:

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/run_hunyuan_trial.py --model full --resolution 512 --steps 50 --seed 42 --version v02
```
