# Lizardfolk design specification — proposal v01

Status: design review, not a production lock. Owner approved preparing the package, not every new proportion or image detail. This document supplies design and assembly prerequisites; implementation sequencing is deliberately deferred.

## Style and presence
Warm, expressive reptilian people with sturdy adult proportions, broad hand-cut shapes and practical clothing. Friendly does not mean infantile; authoritative does not mean hostile.
- Rounded muzzle, generous eyes and gentle cheek/brow transitions create approachability.
- Broad torso, stable feet and substantial hands create capability.
- Knights gain authority through upright posture, a framed brow and broad armor planes. They share the inhabitant anatomy.
- Dragon ancestry appears in a single swept horn pair, low crest, snout and tail. Literal transformation, fire breath and biological caste differences are undecided.
- Fur/hide clothing and forged armor belong to the same visual culture. No specific real-world cultural iconography is proposed.
- Friendly, capable and authoritative are roles/expressions available to either body preset, not male/female personality rules.

Palette: skin #3D754D; belly/horns/claws #D9C9A0; fur #A38761; hide/wood #75573D; stone/armor/pupils #42484B; eyes/trim #C18A45.
All faces flat shaded and matte, roughness 1.0. Small per-face brightness variation around ±5%. Geometry, not texture, provides detail. Character facets approximately 5–10 cm, with smaller geometry reserved for eyes, fingers and mouth. No glossy eyes, catchlight decals, smooth gradients, hair strands or painted scales.

## Reference authority
Owner clarification: the new male head close-ups are preferred. For the head trial, the TOP ROW of `lizardfolk-design-kit_detail-head_v01.png` is the facial authority. Male faces in the assembled clothing sheet and earlier images are superseded for facial design; those images remain usable for clothing only. See `head-trial-proposal.md` for the proposed Blender workflow.

1. Owner's explicit decisions and art/AGENTS.md constraints.
2. Approved written dimensions and fit rules; currently these are proposals.
3. Head sheet for facial relationships; body sheet for general silhouette; clothing sheet for component vocabulary.
4. Mood and scene images for feeling, not measurements.
AI-generated view labels, scale figures and dimension bars do not make the images exact orthographic drawings. Existing Blender v04 is useful comparative evidence, not the new source of truth. STYLE.md remains owner-edited; the style paragraph above is a proposed addition, not a silent replacement.

## Two adult fit presets
All dimensions in meters, full extents, neutral standing posture. Anatomical height is sole to skull crown, excluding horns and crest. M and F identify the initial male/female fit targets, not exclusive apparel categories.

| Measurement | M | F |
|---|---:|---:|
| Anatomical height | 1.88 | 1.78 |
| Shoulder outer width, bare body | 0.55 | 0.47 |
| Chest width / depth | 0.42 / 0.29 | 0.37 / 0.27 |
| Waist width / depth | 0.32 / 0.25 | 0.30 / 0.24 |
| Hip width / depth | 0.40 / 0.28 | 0.39 / 0.28 |
| Head width / height / length, no horns | 0.25 / 0.29 / 0.34 | 0.24 / 0.27 / 0.30 |
| Tail rearward reach | 1.10 | 1.05 |
| Tail base diameter | 0.20 | 0.18 |
| Hand length / width | 0.18 / 0.10 | 0.17 / 0.09 |
| Foot length / width | 0.25 / 0.13 | 0.24 / 0.12 |

These are fit anchors rather than a fully constrained anatomical blueprint. Measure circumferences from the eventual approved cross-sections; do not derive a tight garment from width alone.
Keep shoulder, hip and knee landmarks human-like for current rig compatibility. Large calves or feet must not imply an extra digitigrade joint. Aim for roughly 6.5 head heights, not oversized infant heads. The body sheet exaggerates hips and narrow waists: written targets take precedence.
Use one skeleton hierarchy/naming convention with preset-specific rest positions; identical bone lengths are not required. Reuse of animation requires compatible proportions and later pose validation.

## Face relationships to approve
- Both eyes are visible in true front view; generous amber area with dark elongated pupils. Target visible eye opening: M 0.050 × 0.038, F 0.052 × 0.040.
- Initial eye-center separation M 0.13, F 0.12. Treat as tuning targets, not approved final coordinates.
- Eye facing starts about 25–35 degrees outward from forward, mirrored. Front/side/three-quarter must agree; no floating far eye or exposed back of eyeball.
- Socket, brow, cheek and nose bridge form one designed facial assembly. Individual eyes may be separate pieces but are fitted to a compatible head, not universally interchangeable.
- Blunt muzzle with clear vertical thickness; full pale lower jaw and one clean closed mouth seam. At most one visible small tooth per side.
- One swept horn pair; crest low enough not to replace the skull silhouette. Female distinction is a slightly shorter muzzle and gentler forms, not eyelashes or human anatomy.
- The head image's glossy highlights and thin black eyeliner-like edges are not construction targets. Use matte amber inserts and substantial geometric eyelids.

## Shared design pose and coordinates
Design pose: neutral standing A pose, arms about 25 degrees away from vertical, elbows nearly straight, hands relaxed/palms inward, feet planted beneath a stable stance. Tail extends rearward and curves down without touching legs.
Blender design space: meters, +Z up, -Y forward, +X character-right. Origin at ground midway between feet. Engine conversion must be explicit later: Blender (x,y,z) maps to Bevy (x,z,y) for the existing -Z-forward convention; this swaps handedness, so winding/normals must be handled by the eventual exporter. No export implementation is specified here.
Use semantic landmarks independent of axis convention: pelvis, chest, neck base, shoulder/elbow/wrist L/R, hip/knee/ankle L/R, tail base and grip L/R.

## Modular boundaries
| Module | Attachment / owner | Fit constraints |
|---|---|---|
| Head assembly | head joint | Own eyes, sockets, muzzle and jaw as a coherent design |
| Horn pair / crest | named head landmarks | Compatible head family; clear helmet |
| Mantle or collar | chest/upper torso | Neck aperture, shoulder envelope, arm elevation |
| Wrap vest or harness | torso | Chest/waist cross-sections, shoulder opening |
| Belt | pelvis | Waist contour; independent from vest |
| Hip panels | pelvis | Hip contour, knee clearance, rear tail corridor |
| Cuffs | forearm L/R | Forearm profile, wrist and elbow clearance |
| Knight shoulders | upper arm L/R | Collar/neck clearance throughout arm motion |
| Chest/back armor | torso | Own complete armor shell, no exposed abdomen gap |
| Greaves | shin L/R | Knee and ankle clearance, open clawed toes |
| Spear / tools | hand grip socket | Grip diameter and local alignment |

Body remains a coherent anatomy specification even if built from rigid segment meshes. Clothing assets have their own thickness, inside faces and attachment metadata. Do not weld outfit geometry into body geometry.

## Clothing fit and assembly rules
Provisional garment-to-body resting clearance: hide 0.015–0.025 m; rigid armor 0.025–0.040 m. These are starting clearances, not collision guarantees.
- Broad fur mantle: approximately M 0.65 / F 0.57 wide, 0.22–0.25 drop, 0.04–0.06 thick. Continuous solid base and six large silhouette clumps.
- Compact collar: M 0.56 / F 0.52 wide, 0.14–0.16 drop; supports armor combinations better.
- Vest: fitted to both cross-section presets, approximately M 0.49 / F 0.46 tall. Separate diagonal overlap panel and plain back; independent belt.
- Hide panels: four pieces, front/left/right/rear; rear piece is bifurcated around tail corridor. Drop 0.25–0.30, thickness 0.025–0.035.
- Tail corridor at rest: start at 0.26 m width M / 0.24 F with an open lower split; widen as needed for later swing/crouch tests. Tail is not threaded through a tight decorative hole.
- Cuffs: about 0.15 long, 0.02 thick; size inner contour to forearm plus clearance.
- No cloth simulation or dangling ties. If a rigid hip panel obstructs stepping, shorten or reshape it rather than assuming cloth motion.

| Combination | Initial rule |
|---|---|
| Compact collar + vest + belt/panels | Supported candidate |
| Mantle + harness + belt/panels | Supported candidate |
| Mantle + vest | Possible, requires shoulder/bulk check |
| Collar + knight shoulder armor | Supported candidate, requires pose check |
| Large mantle + knight shoulders | Excluded until a dedicated compatible fit exists |
| Harness + vest | Choose one by default; no automatic stacking |
| Two belts or two hip-panel sets | Mutually exclusive |
| Any upper-body item + tail | Must leave dorsal/tail attachment paths clear |

## Reuse contract
Each future module should record: asset ID/version, source project, license/provenance, supported body-fit IDs, occupied layer/slot, attachment landmark and local transform, material roles, bounds, thickness, compatible/excluded items and validation poses.
Example asset ID: lizardfolk.fur-collar.compact.fit-f.v01. A counterpart fit-m shares design identity, not necessarily identical vertices.
Keep clean source geometry and semantic material roles. Reuse inside Facet can be direct after validation; other projects need rig/axis/scale/material adapters. Cross-project plug-and-play is not promised.

