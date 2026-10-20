# Hunyuan3D 2.1: 256 resolution / 5 steps

User prefers the 2.1 design over the earlier 2.0 outputs. This trial tests a faster configuration of the same 2.1 checkpoint, reference image, seed 42 and guidance 5.0. No cleanup applied.

Completed 2026-10-17. Generation succeeded technically in 50.06 seconds (19.02 seconds sampling), excluding startup/load and export, versus 488.08 seconds for 512 / 50. Peak PyTorch allocated GPU memory: 1.369 GiB, not total VRAM. Raw output: 202,303 vertices / 407,522 triangles; Blender imports matching counts.

Visual result FAILED: narrow, fragmented, striated pieces instead of a recognizable full character. All four matching-camera views confirm the failure; the Blender width is only 0.406 units versus 1.361 for the previous 2.1 run. This is not merely softer detail or lower polygon density. Preserve v01 as the usable 2.1 result.

Both extraction resolution and sampling steps changed, so this experiment cannot isolate the cause. A useful next diagnostic is extracting the saved 50-step v01 latent at 256, which isolates extraction resolution without repeating sampling. Alternatively run 256 / 50. Do not conclude that 256 alone is unusable from this result.

Artifacts: `lizardfolk-female_geometry_21_v02.glb`, `latent_21_v02.pt`, `benchmark_21_v02.json`, `lizardfolk-raw-comparison-21_v02.blend`, and comparison sheets `lizardfolk-raw-comparison-21_review_v02.png` and `lizardfolk-raw-comparison-21_detail_v02.png`. Existing v01 preserved. Same reference SHA256 as v01, recorded in benchmark JSON.

Reproduction from art (new version to preserve existing files):

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/run_hunyuan21_trial.py --version v03 --resolution 256 --steps 5
```

Runner now exposes steps and resolution; defaults remain 50 and 512. Same memory-mapped FP16 loader and block offloading as v01. The five-step setting uses the full 2.1 checkpoint, not the Mini Turbo checkpoint.
