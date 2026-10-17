# Warm broadleaf: modeler notes

## Dimensions (authoritative targets)
- Overall: 9 m high × 7 m wide × 6 m deep.
- Trunk: 0.8 m diameter; main fork around 3 m above ground.
- Root flare: roughly 1.6 m across, buried 0.5 m into terrain.
- Main branches: 0.5–0.7 m diameter; never design thin exposed twigs.
- Foliage clumps: 2.7–3.7 m across, vertical size about 75% of horizontal.

## Palette
- Bark: #75573D.
- Lower foliage: #528736; middle: #66993B; upper: #80A640.
- Scene grass: #73A84F; earth: #876342.
- Use engine materials, not sampled image colors. Reference lighting is warmer/yellower and has stronger facet contrast than the intended base palette.

## Breakdown
Environment uses trees.rs density primitives, NOT lowpoly.rs character mesh primitives.
- Trunk and roots → connected Form::Limb tapered capsules; gently wandering spine, broad Y fork.
- Branches → intersecting Form::Limb capsules, all connections volumetric.
- Canopy → overlapping Form::Blob ellipsoids, asymmetrical lobes; connect each lobe to wood or adjoining foliage.
- Existing LUMPS = 0.28 m provides foliage silhouette irregularity. No leaf cards or modeled individual leaves.
- No articulated joints. Tree destruction and detached parts follow terrain systems.

## Must keep
Generous rounded crown; gently leaning trunk and readable thick forks; asymmetry without spiky foliage.

## Variation
Lean direction, fork heights, crown lobe positions and sizes, foliage material selection. Preserve connected volumes and readable gaps below crown.

## Engine findings
- mesher.rs: triangles remain within individual sampled cells, with vertices interpolated on cube edges. 0.25 m voxel spacing is not an equal triangle-edge length: edges vary, with an upper cell-diagonal bound of about 0.433 m at this resolution.
- MeshSettings.interpolation controls true surface interpolation versus edge midpoints. Each triangle has its own normal and uniform vertex color.
- trees.rs: MIN_LIMB = 0.24 is enforced as a RADIUS, so minimum nominal limb diameter is 0.48 m at 0.25 m voxels. At coarser LOD the radius floor is max(0.24, voxel × 0.75).
- Existing broadleaf trunk radius is 0.30–0.42 m. Terminal foliage ellipsoid radii are 1.35–1.85 m horizontally with 0.75 vertical squash.
- Existing pine height 10–16 m, 5–8 cone tiers; palm height 6–9 m, 8–10 thick capsule fronds.
- palette.rs currently uses 0.08 facet brightness jitter; art instructions suggest about 0.05. Keep reference contrast restrained; no engine change is proposed.

## Reference limitations / review
Images were visually reviewed. These are art-direction concepts, not engine renders or exact coordinate drawings.
The turnaround's human-to-tree ratio suggests roughly 6.7 m instead of the requested 9 m; use the dimensions above. Views approximate a shared design but are not guaranteed geometrically identical.
Some illustrated triangles exceed the intended cell scale, particularly on the concept foreground. Do not reproduce these as hand-built coarse polygons; use the engine mesher.
The sheet background has slight tonal variation despite the flat-background prompt. The concept sky/clouds are illustrative context, not proposed environment assets.

