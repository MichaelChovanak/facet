# Raw Hunyuan3D 2.1 comparison

Completed 2026-10-17 on RTX 3070 Ti Laptop (8 GB VRAM), approximately 16 GB system RAM. Geometry generation succeeded; no cleanup, texture generation, rigging or scale fitting was applied.

## Measured results

| Model | Extraction / steps | Generation time | Raw triangles |
|---|---|---|---|
| Mini Turbo 2.0 | 256 / 5 | 31.35 s | 324,684 |
| Full 2.0 | 512 / 50 | 321.88 s | 1,035,268 |
| 2.1 | 512 / 50 | 488.08 s | 1,075,990 |

One sample per model, same female cutout, seed 42 and guidance 5. These are practical workflow comparisons, not a controlled architecture benchmark: Mini uses a different sampling budget/resolution and the 2.1 offloading implementation differs. Times exclude downloads, interpreter/import startup and final GLB export. 2.1 sampling took 137.39 seconds; the remaining generation time includes VAE extraction. Peak PyTorch allocated GPU memory was 2.395 GiB, not total VRAM usage. System RAM was tight during sampling.

## Visual assessment

- **Face:** Mini retains the largest, clearest eye sockets and friendliest expression. 2.1 has a broad, elongated muzzle with a readable mouth line, but the eyes are small, uneven and partially filled in. Full 2.0 also loses the large eyes. None delivers the reference face without remodeling.
- **Clothing:** 2.1 has a clearer diagonal wrap than full 2.0 and distinct layered skirt edges. The clothing remains fused with the body. Shoulder fur reads as hard overlapping plates in all three.
- **Hands:** 2.1 returns to chunky curved claws; full 2.0 has longer, more slender fingers. Finger separation and joints still require inspection and reconstruction for animation.
- **Tail:** 2.1 generates a thick curved tail with substantial overlapping plates, shorter in its visible extent than full 2.0. Full 2.0 has the broadest sweeping tail silhouette. These are inferred interpretations of the single image.
- **Scales:** 2.1 still makes a long hanging mane across the upper back. It does not resolve the requested body-attached scale design. This visual review does not certify connected components or watertightness.

Recommendation: retain Mini as the strongest facial starting point from these three samples. 2.1 provides useful body and clothing shapes but is not a clear overall replacement. Its extra polygons are not Facet-ready geometry; a deliberate low-poly reconstruction and separate rigid parts remain necessary.

## Artifacts

- `lizardfolk-female_geometry_21_v01.glb`: original generated mesh, 537,981 vertices.
- `latent_21_v01.pt`: saved generation latent before extraction.
- `benchmark_21_v01.json`: measured generation metadata and reference SHA256.
- `lizardfolk-raw-comparison-21_v01.blend`: all three imports in a separate comparison scene, 2.1 visible.
- `lizardfolk-raw-comparison-21_review_v01.png`: matching front, side, back and three-quarter views.
- `lizardfolk-raw-comparison-21_detail_v01.png`: matching face and hand closeups.

Gray Workbench display, matching orthographic cameras, original import scale and normals. Blender imports 1,075,974 triangles for 2.1 (16 fewer than the raw export) and 1,035,258 for full 2.0 (10 fewer), reflecting importer handling of degenerate faces, not an authored cleanup pass.

## Reproduction

From `art/` in PowerShell, with the cached repository and checkpoint:

```powershell
& .tools/hunyuan-env/Scripts/python.exe tools/run_hunyuan21_trial.py --version v02
```

The runner rejects an existing output. Official source checkout: `82920d643c0dc2f7bfd7255f45f62d386edfe60c`, `.tools/Hunyuan3D-2.1`. Model: `tencent/Hunyuan3D-2.1`, `hunyuan3d-dit-v2-1`, original FP16 checkpoint (7,366,389,768 bytes). Dependencies recorded in `requirements-21-local.txt`.

The loader uses a memory-mapped checkpoint and meta initialization, streams transformer blocks from CPU to GPU, and releases the diffusion model before moving the VAE to GPU. No quantization or upstream source edits. The reported 1.17-second loading stage is lazy setup; checkpoint pages are read during subsequent work, so it is not comparable to the earlier eager loading times.
