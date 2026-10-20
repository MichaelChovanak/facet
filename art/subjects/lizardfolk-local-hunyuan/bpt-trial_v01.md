# BPT on native Hunyuan 128 mesh

2026-10-18. Requested experiment on `lizardfolk-female_geometry_21_v04.glb`, not the dissolve cleanup. Original and all earlier trials preserved.

Local inference ran successfully on RTX 3070 Ti Laptop 8 GB. However, the generated asset is incomplete and NOT approved for use. It reached the checkpoint's 10,000-token sequence limit without emitting EOS. The head has large missing regions and absent horns; fingers and garment/scale detail are simplified substantially. Body, legs and tail retain their broad silhouette with more economical, irregular triangle placement. The result demonstrates local feasibility, not successful full-character retopology.

## Measurements

- Source: 32,458 vertices / 64,912 triangles.
- Output: 2,411 vertices / 4,742 triangles, roughly 92.7% fewer triangles; this reduction includes lost/missing geometry.
- Encoding + generation + export: 404.89 seconds, excluding dependency setup, download, model loading and Blender renders.
- Peak PyTorch allocated GPU memory: 2.986 GiB, not total VRAM. One mid-run nvidia-smi reading showed 3,228 MiB total device use.
- Seed 42, temperature 0.5, top-k 50, top-p 0.95, 4,096 input points with normals, FP16, full 10,000-token limit.

Input mesh was normalized to the official 1.9-unit bounding-box extent and sampled with the official 50,000-to-4,096 point procedure. The inverse normalization was applied to the result, preserving source coordinates for comparison rather than fitting output bounds. Input hash and transformation recorded in `bpt-benchmark_v01.json`; sampled conditioning points, encoded conditioning and output tokens are saved.

## Local setup

Official source `Tencent-Hunyuan/bpt`, commit `4e6510e7ebaac6d21f558252ad7eb573aed0234a`, under `.tools/bpt`. Official checkpoint `whaohan/bpt/bpt-8-16-500m.pt` (1,636,512,878 bytes), under `.tools/bpt-weights`. All 802 state tensors matched strictly; approximately 711.45 million parameters/tensor elements including conditioner.

Runner `tools/run_bpt_trial.py` uses memory-mapped weights and meta initialization. It allowlists inert local containers for three DeepSpeed metadata classes while retaining PyTorch weights-only loading; optimizer metadata is discarded. Dependencies installed separately in `.tools/bpt-deps`, recorded in `bpt-dependencies_v01.txt`, reusing the existing CUDA PyTorch runtime. Upstream source was not modified.

Point encoder runs on GPU first and then moves to CPU before the transformer runs on GPU. This avoided the documented larger VRAM requirement without quantization or transformer offload. No assumption that all BPT settings fit 8 GB is warranted from one run.

The live Blender MCP was unavailable. Matching views were rendered with local Blender 5.2 in background factory-startup mode, leaving live scenes untouched. `compare_bpt_v01.py` creates the standalone comparison scene; `make_bpt_sheet_v01.py` assembles labeled sheets. The GLB has only upstream postprocessing (merge duplicate vertices, remove duplicate faces, fix normals) and inverse normalization, no artistic repair.

## Deliverables and next experiments

- `lizardfolk-128-bpt_v01.glb`: incomplete raw trial.
- `lizardfolk-128-bpt-comparison_v01.blend`: original and trial in one scene.
- `lizardfolk-128-bpt_review_v01.png` and `lizardfolk-128-bpt_detail_v01.png`.
- `bpt-benchmark_v01.json`, `bpt-validation_v01.json`.

Do not replace the accepted 128 source. Possible next experiments: another seed or part-wise reconstruction, particularly separating head/horns from the body to reduce sequence pressure. Simply extending the token cap is not supported by the checkpoint's fixed learned position embedding. These follow-up experiments have not been run. The existing runner rejects an existing output; version its paths before another run.
