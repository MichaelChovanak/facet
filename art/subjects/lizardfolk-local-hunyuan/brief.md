---
status: draft
---
# Local female lizardfolk generation trial

Benchmark local image-to-3D generation on the RTX 3070 Ti Laptop GPU, using the female fur-clothing cutout. Geometry only; raw output is retained for evaluation, not approved for game use.

Source image: ../lizardfolk-female/lizardfolk-female_cutout_v01.png
Model: tencent/Hunyuan3D-2mini, hunyuan3d-dit-v2-mini-turbo.

Comparison extension: full `tencent/Hunyuan3D-2`, `hunyuan3d-dit-v2-0`, 512 extraction resolution, 50 standard sampling steps, same reference/seed. Evaluate raw silhouettes, face, hands, clothing and scales before cleanup. Completed comparison: `raw-comparison_v01.md`.

2.1 extension: `tencent/Hunyuan3D-2.1`, `hunyuan3d-dit-v2-1`, same reference/seed, 512 extraction resolution and 50 steps. Completed successfully with block CPU offloading; raw three-way comparison: `raw-comparison-21_v01.md`. Remains draft, not approved for game use.
