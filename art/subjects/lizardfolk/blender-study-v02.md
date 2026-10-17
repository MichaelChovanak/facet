# Furclad Blender refinement v02

File: `lizardfolk_furclad_v02.blend`. Final studio preview: `lizardfolk_blender-study_v05.png`. The v01 blend and all earlier renders are retained.

Reference remains the furclad figure in the upper row of `lizardfolk_turnaround_v01.png`; custom geometry is allowed by the owner's updated instructions.

## Changes
- Broader, two-tier mantle with solid edges, a neck ruff, shoulder clearance and an open center neckline.
- Angled amber eyes visible in front and side views, vertical pupils, lower forehead, stronger brow and overlapping cheek/nape plates.
- More shaped upper arms, thighs and calves, removing the separate spherical kneecaps.
- Curled right-hand fingers, green thumb with a separate ivory claw, and lower, broader dorsal tail scutes.
- Overlapping upper/lower hide panels, a longer layered loincloth and a diamond belt buckle.
- Flat mesh normals recalculated; existing matte palette and approximate dimensions retained.

## Verification and remaining work
Inspected studio renders and front, right, back and three-quarter viewport views. The mantle was raised over the shoulders and widened around the neckline after the initial rendered fit checks.

This remains a static, multi-part concept mesh, not an animation-ready asset. No armature, deformation testing, retopology, UV mapping or game export is included. The silhouette and garment fit are closer to the reference; the fur and anatomy remain stylized approximations rather than exact reconstruction.

`refine_furclad_v02.py` applies this pass to the open v01 scene. It refuses to overwrite an existing v02 blend.
