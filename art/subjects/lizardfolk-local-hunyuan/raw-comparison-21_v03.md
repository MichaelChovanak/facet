# Hunyuan3D 2.1: 256 resolution / 50 steps

Completed 2026-10-17. Reused `latent_21_v01.pt` from the successful 50-step, seed-42, guidance-5 generation using the same female cutout. Re-extracted at 256 with the same VAE and marching-cubes path. No new diffusion sampling, cleanup or scale fitting. This isolates extraction resolution from the 512 / 50 result.

SUCCESS: the full character, clothing, tail, horns and mane retain their shapes. Matching cameras show close agreement at full-body viewing size. Face, fur edges and fingers show more grid stepping in closeups. This is usable as a raw reconstruction source, not yet a game-ready asset.

- 133,586 vertices, 267,176 triangles (Blender counts match export).
- About 75.2% fewer triangles than the 512 result's 1,075,990.
- Extraction took 30.14 seconds, excluding loading and export; this is NOT a new full-generation runtime.
- Peak PyTorch allocated GPU memory for extraction: 0.850 GiB, not total device VRAM.
- Adding the previous measured 137.39-second sampling time gives an estimated 2m48s sampling-plus-extraction workflow; not a measured fresh end-to-end run.

The earlier 256 / 5 output failed while this 256 / 50 output succeeds, implicating the five-step sampling configuration rather than 256 extraction alone. This does not establish the minimum sufficient number of steps.

Preserved artifacts: `lizardfolk-female_geometry_21_v03.glb`, `benchmark_21_v03.json`, `lizardfolk-raw-comparison-21_v03.blend`, matching full-body and detail sheets `lizardfolk-raw-comparison-21_review_v03.png` and `lizardfolk-raw-comparison-21_detail_v03.png`. Previous versions unchanged.

Reproduction (choose an unused version):

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/extract_hunyuan21_saved.py --version v04 --resolution 256 --steps 50
```

The extraction runner always uses the saved v01 latent and rejects other step counts. For fresh image-conditioned sampling, use `tools/run_hunyuan21_trial.py` with the same flags.
