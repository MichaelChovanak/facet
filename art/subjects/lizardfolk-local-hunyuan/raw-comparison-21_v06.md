# Hunyuan3D 2.1: 64 and 32 / 50 steps

Completed 2026-10-17. Both extracted from the same saved v01 50-step latent, seed 42, guidance 5, original female cutout. No sampling rerun or cleanup. Matching-camera raw comparison with 128.

| Resolution | Version | Vertices | Triangles | Extraction seconds |
|---|---|---|---|---|
| 128 | v04 | 32,458 | 64,912 | 4.38 |
| 64 | v05 | 7,633 | 15,258 | 1.15 |
| 32 | v06 | 1,754 | 3,500 | 0.74 |

Times exclude loading/export and prior diffusion sampling. Blender imported counts match exported counts. Peak PyTorch allocated extraction memory: 0.714 GiB at 64, 0.713 GiB at 32; not total VRAM.

64 retains the main character silhouette, curved tail, horn shapes and broad outfit, but facial features and individual fingers/scales largely merge. Pronounced grid stepping and tiny detached fragments remain. 32 retains only the broad body/tail shape; face is effectively blank, hands become mitts, horns shorten and clothing edges disappear. Neither is an authored low-poly topology or a validated game-ready asset. They could be starting points for distant LOD experiments after cleanup, but distances have not been tested. 256 remains the better source for preserving the design during deliberate simplification.

Artifacts: raw GLBs and Blender scenes with `_21_v05` (64) and `_21_v06` (32); individual benchmark JSON files. Sheets `lizardfolk-raw-comparison-21_review_v06.png` and `lizardfolk-raw-comparison-21_detail_v06.png` show 128 / 64 / 32 from top to bottom. Prior versions preserved.

Reproduce using unused versions:

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/extract_hunyuan21_saved.py --version v07 --resolution 64 --steps 50
& .tools/hunyuan-env/Scripts/python.exe tools/extract_hunyuan21_saved.py --version v08 --resolution 32 --steps 50
```
