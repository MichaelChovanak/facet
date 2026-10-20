# Simplified lizardfolk base: raw Hunyuan 2.1 review

## Request and method
Generate the simplified unclothed cutout v02 with Hunyuan 2.1, 128 extraction resolution and 50 sampling steps. Inspect planes and ridges before any cleanup. Same seed 42 and guidance 5 as the earlier clothed trial. Fresh diffusion sampling from the new image, not re-extraction of the old latent. Standard ImageProcessorV2 honors input alpha and composites against white; no new background removal or image modification.

Reproduce from art/: `.tools/hunyuan-env/Scripts/python.exe tools/run_hunyuan21_trial.py --version <unused-version> --steps 50 --resolution 128 --image subjects/lizardfolk-female/lizardfolk-female_cutout_v02.png`

## Results
- 19,962 vertices / 39,928 triangles, versus 64,912 triangles for clothed raw128 v04 (38.5% fewer).
- 131.90 seconds sampling; 137.98 seconds sampling plus extraction; 1.19 seconds loading.
- PyTorch peak allocated 1.37 GiB (not total GPU memory).
- Watertight, zero boundary edges and zero edges shared by more than two faces. These edge checks do not certify absence of self-intersections.
- Saved original raw GLB and sampled latent. No decimation, dissolve, remeshing, plane snapping, rigging, coloring, or surface cleanup.

## Visual findings
Compared source and flat-shaded gray renders from front, side, back and three-quarter, plus face, torso and leg closeups. Broad shape breaks survive across the chest, shoulders, pelvis and shins. Overall simpler silhouette and absence of small ornament make this a better candidate for controlled simplification. However, face and cheeks are rounded, broad surfaces retain small triangulated ripples, and several intended sharp boundaries are softened. The input planes are only partially preserved, not recovered as exact polygon boundaries. Fingers remain simplified and rounded. The tail is inferred as a long rearward extension rather than the source image's shorter sideways arc; single-view ambiguity affects depth. No eye colors are generated in this shape-only trial.

## Geometry diagnostics
Adjacent-face angle median: 3.97 degrees, compared with 6.79 in v04. Edges below 5 degrees: 56.51%, compared with 40.54%. This indicates gentler local variation but does NOT establish large coplanar regions: curved surfaces also have small neighboring normal angles.

A stricter exploratory diagnostic sampled 1,000 area-weighted face centers per mesh. It fits planes to nearby triangle centers within radius 2.5% of vertical height, with area weights. Median neighborhood 90th-percentile normal deviation is 38.11 degrees (old: 45.72). Only 0.6% of neighborhoods meet both RMS below 0.05% of height and 90th-percentile normal deviation below 5 degrees. These thresholds are strict; neighborhoods can cross intended ridges and nearby surfaces. Do not interpret this as a literal percentage of planar surface or a controlled style-improvement score. Different reference shapes confound the comparison. No original 3D ground-truth reference is available for exact ridge correspondence.

## Verdict
PASS as a raw research trial; NO-SHIP as a Facet game asset. It remains above the 20,000-triangle cap and lacks the required materials, rigid bone parts, and ground origin. Promising for a separate conservative, ridge-aware simplification experiment, but broad-facet recovery is not solved. No cleanup performed in this request.

## Artifacts
- `lizardfolk-female_geometry_21_v07.glb`: untouched raw generation.
- `latent_21_v07.pt`: new 50-step latent.
- `lizardfolk-base-128-raw_v07.blend`: review scene including old and new raw meshes; flat shading for display, no geometry modification.
- `lizardfolk-base_review_v07.png`, `lizardfolk-base_detail_v07.png`: inspected contact sheets. Reference and model are not pixel-scale-matched; raw view cameras use a common scale.
- `benchmark_21_v07.json`, `base-planarity_v07.json`: runtime and diagnostics.
- `review_base_v07.py`, `make_base_sheet_v07.py`, `analyze_base_v07.py`: reproducible review tools.

## Multi-view support
The installed 2.1 checkpoint config explicitly selects SingleImageEncoder/DinoImageEncoder and ImageProcessorV2. Although the source tree includes MVImageProcessorV2 and multiview encoder code, that does not make these single-view weights multi-view trained. A list of independent images is not a substitute for joint multiview conditioning.

Tencent provides separate Hunyuan3D-2mv weights, fine-tuned from 2.0 for multiview controlled shape generation: https://huggingface.co/tencent/Hunyuan3D-2mv . Official usage: https://github.com/Tencent-Hunyuan/Hunyuan3D-2/blob/main/examples/fast_shape_gen_multiview.py . This is a plausible local follow-up using distinct weights and consistent front/side/back reference images; this laptop has not yet benchmarked 2mv. Multi-view texture painting is separate from geometry conditioned on multiple input views. Multiple views can constrain silhouette and depth, but do not guarantee planar low-poly topology. No extra model downloaded or multiview run launched.
