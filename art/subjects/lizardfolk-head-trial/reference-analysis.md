# Male head trial — reference analysis
Source: ../lizardfolk-design-kit/lizardfolk-design-kit_detail-head_v01.png, male top row ONLY.
Target: standalone Facet character head, close visual match, static rigid parts, no body or clothing.
Current full-body model is preserved as history; no old head geometry will be reused.

## Visual interpretation before modeling
Rounded broad cranium, full short muzzle, substantial pale jaw, large upright amber eye apertures, tapered dark pupils, brow/cheek encircling the eyes, one swept horn pair, low green crest. Warm alert adult expression.
Front is the identity anchor; three-quarter checks eye seating and muzzle volume. Profile controls depth. Top is an auxiliary view with inconsistent horn projection; resolve into one symmetric 3D object.
Approximate ratios estimated from visible top-left face (not exact tracing): eye center separation about 0.45–0.50 of cheek width; visible eye width 0.18–0.22 of cheek width; eye height roughly 0.23 of skull height; muzzle front width around 0.55–0.65 cheek width. Eye centers above midpoint of nose-to-crown interval. Male reference has a fuller snout than female, but no thin crocodile wedge.

## Production brief
Scale draft: bare skull ~0.25 wide, ~0.26–0.29 high, ~0.34 deep, neck stub below. +Z up, -Y forward; attachment at origin. Keep proportions before forcing exact prior dimensions.
Working target 400–800 evaluated triangles, max 1200. Four base palette roles plus derived skin/amber shades. No image textures or UV requirement.
Matte green #3D754D, pale #D9C9A0, amber #C18A45, dark #42484B. Roughness 1, flat normals. The reference's glossy eye glints and painted lid outlines will become matte color inserts and geometric eyelids.
Comparison cameras: front, right profile, three-quarter ~35 degrees and top; orthographic. Uniform light gray background, upper-left sun plus ambient fill, no rim, DOF or blur.
Hero features: paired embedded large eyes, pale full jaw, blunt nose, single horn pair, green crest.
Inferred: rear skull, neck underside and exact depth transitions.

## Execution
Apply blender-director/reference matching, creature-artist and character-artist for form, cartoon-style for expression, blender-modeler for low-sided mesh, materials/lookdev and qa-review.
Capture early geometry checkpoint before horns/crest. Use fixed cameras throughout iteration. Keep model, scripts, settings and gap report in this folder. Three correction batches maximum before reporting unresolved match gaps.

