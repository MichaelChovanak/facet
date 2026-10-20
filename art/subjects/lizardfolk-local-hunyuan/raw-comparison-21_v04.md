# Hunyuan3D 2.1: 128 resolution / 50 steps

Completed 2026-10-17. Re-extracted the same saved `latent_21_v01.pt` (50 steps, seed 42, guidance 5, original female cutout) at 128. No new sampling or cleanup. Previous versions preserved.

Result: recognizable complete character with the same broad silhouette, tail and clothing. Compared to 256, the eyes, mouth, horns, claws and layered scales lose definition. Coarse grid-aligned triangles and stair-stepped edges are conspicuous even in the full-body renders. The regular extraction grid does not replace deliberate Facet-style topology. Prefer 256 as the reconstruction source; 128 is useful as a lighter preview.

32,458 vertices / 64,912 triangles, matching Blender import. This is 75.7% fewer triangles than 256 (267,176). Extraction took 4.38 seconds, excluding loading and export, versus 30.14 seconds at 256. These are extraction-only times: both reuse prior 50-step sampling. Peak allocated PyTorch GPU memory during extraction was 0.728 GiB, not total VRAM.

Artifacts: `lizardfolk-female_geometry_21_v04.glb`, `benchmark_21_v04.json`, `lizardfolk-raw-comparison-21_v04.blend`. Matching-camera sheets `lizardfolk-raw-comparison-21_review_v04.png` and `lizardfolk-raw-comparison-21_detail_v04.png` show 256 above 128. Raw geometry, same gray display and framing, no scaling or mesh editing.

Reproduce with an unused version:

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/extract_hunyuan21_saved.py --version v05 --resolution 128 --steps 50
```
