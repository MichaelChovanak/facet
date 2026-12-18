# Jungle player models

[Review both designs](README.md) · [Runner](../coral-runner/notes.md) · [Gatherer](../canopy-gatherer/notes.md)

The [lineup](jungle-player_variants_v01.png) sets the costume shapes. The [arm study](jungle-player_detail-first-person_v01.png) sets the wrist colors. The [turnaround](jungle-player_turnaround_v01.png) supplies approximate proportions. Use the rig for dimensions. The Keeper remains a sketch.

## Fit and movement

Both models face −Y in Blender. Left is +X. The origin is the ground between the feet. In idle, the skull reaches 1.88 m and the eyes sit at about 1.727 m. Shoulder height is 1.483 m. Pivot spacing is 0.474 m for the Runner and 0.526 m for the Gatherer. Shoulder to elbow is 0.30 m, elbow to wrist 0.25 m. Hip, knee and ankle heights are 0.955, 0.490 and 0.098 m.

| Chain from parent to child | Movement and attached parts |
| --- | --- |
| `pelvis` → `torso` → `head` | Root and stride carry the belt and hip bag. Chest turns with the top and scarf or cape. Aim turns the face, hair and hat. |
| `torso` → `upper_arm.L/R` → `forearm.L/R` → `hand.L/R` | Reach rotates the shoulder and sleeve, elbow and cuff, then wrist and fingers. The tool hand is right. |
| `pelvis` → `thigh.L/R` → `shin.L/R` → `foot.L/R` | Stride rotates the upper trousers, knee and ankle independently. The boot sole follows the foot. |

Every part is a closed solid or group of solids attached to one bone. Pieces overlap at joints. Both GLBs passed the [reimport checks](check_models.py) for hierarchy, unique names, grounded bounds, materials, topology and contact in idle. The arm tests use Facet’s own upper-arm rotation. The game drives the joints. The exports contain no animation clips.

## Local preview and builds

[Play Facet.cmd](<Play Facet.cmd>) starts [preview.ps1](preview.ps1). It stages both GLBs under `art/.tools/jungle-player/assets/models`. The local executable uses the existing demo source and a private asset path. A fresh link requires rustc, the Windows linker and matching Facet demo release libraries and build output under `target/release`. Use `-Rebuild` after changing engine libraries. The launcher refreshes the GLBs every run.

Run from `art/` in PowerShell. The first command opens the gallery. The remaining commands make two scratch builds and audit the scratch and review GLBs.

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File subjects/jungle-player/preview.ps1 -View Pair -Distance 5
$blender = 'C:/Program Files/Blender Foundation/Blender 5.2/blender.exe'
$opts = @('--background', '--factory-startup', '--python-exit-code', '1', '--python')
& $blender @opts subjects/coral-runner/model/build.py -- --draft
& $blender @opts subjects/canopy-gatherer/model/build.py -- --draft
& $blender @opts subjects/jungle-player/check_models.py -- --draft
& $blender @opts subjects/jungle-player/check_models.py
```

The two entry points share [the scripted geometry](../../tools/jungle_humans.py). Drafts go to `art/.tools/jungle-player/studies/`. Omitting `-- --draft` builds new review files only in an empty output location. Preserve any hand-edited local Blender file as the source. The [studio portrait script](render_pair.py) loads the review GLBs directly and writes the next versioned PNG.

## Player integration still to test

The [current player](../../../crates/facet/src/human.rs) uses a procedural body with fists and feet joined to adjacent segments. The [gallery](../../../crates/demo/src/main.rs) loads the review models through [named joints](../../../crates/facet/src/model.rs). The island prototype uses a separate camera.

For a playable swap, drive the separate hands and feet and hide the head branch in first person. Check for scarf or leaf overlap while looking down. Match the 1.65 m eye height after stance and player scaling. The included hands are relaxed. Test fist and tool variants with the [combat targets](../../../crates/facet/src/combat.rs), starting 0.04 m beyond the wrist for the 0.29 m elbow-to-grip reach. Check torso twist, high steps and crouching with the hip accessories.

Use a 75° vertical field of view for the main demo. Test the shoulder camera 0.55 m right, 0.15 m up and 2.6 m back from the eye with level aim. The jungle reference uses 0.93 radians. In camera space the resting tool grip is 0.16 m right, 0.16 m down and 0.46 m forward. Guards are 0.19 m either side, 0.22 m down and 0.36 m forward.
