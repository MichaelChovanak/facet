# Models: the contract

`assets/models/<subject>.glb` are the Blender-made models the engine loads:
characters, creatures, props, weapons and items. The terrain and trees are
still grown in code.

Models are built in `art/subjects/<subject>/model/` (see `art/AGENTS.md`)
and **promoted** here once reviewed: copy the `.glb` in, then check it:

```
cp art/subjects/<subject>/model/<subject>.glb assets/models/
cargo test --release -p facet model::
```

`models_meet_the_contract` fails on any model here that breaks a rule
marked ✔ below. To see one in the game:

```
cargo run --release -p demo -- --model <subject>[,<subject>..] [--dist 4] [--face R] [--wave]
```

The engine side is `crates/facet/src/model.rs` (`spawn_model`).

## File

- glTF 2.0 binary (`.glb`), one scene, named after the subject.
- ✔ No textures or images. Colors come from materials only.
- Export with +Y up, modifiers applied, and no UVs, cameras, lights or
  animations. `art/tools/facet_blender.py`'s `export()` does all this.

## Space

- ✔ Meters: 1 Blender unit = 1 m.
- **Facing:** the model faces **-Y** in Blender, so Blender's front view
  looks at its face. Its left side is at **+X**, which is Blender's `.L`.
  The engine turns it to face -Z, its own forward.
- ✔ **Origin:**
  - Characters and creatures: the ground between the feet. The feet rest
    on z = 0, centered.
  - Props: the base at the ground.
  - Held items and weapons: the grip point, with the item pointing along
    +Z (up) in Blender.

## Look

The engine makes every model look like the rest of Facet when it loads:
- it splits each triangle into its own flat face;
- it colors the face in its material's base color, with the same ±5%
  per-face brightness jitter as the procedural meshes;
- it puts everything on one shared matte material.

What the model has to give it:
- **One solid color per material.** Use the Principled BSDF base color, at
  roughness 1, not metallic. Use palette colors (`art/STYLE.md`) where they
  fit. Vertex colors, if present, multiply the material color.
- **Glow:** only magic and effects may use emission. A glowing material
  keeps its emissive color.
- **Facets:** characters about 5–10 cm across, props a little bigger.
  Detail comes from geometry and color changes, never painted on.
- ✔ **Budget:** at most 20,000 triangles. A character should come in well
  under that; the procedural humans are about 5k.

## Moving parts: bones

Anything that moves has an **armature**:
- Each part is a separate mesh object, parented **rigidly** to one bone
  (parent type *Bone*, `facet_blender.attach`). Nothing bends between
  bones.
- ✔ Weights are allowed only if each vertex sits fully on one bone.
- A bone's **head is its joint**: the point it turns about.
- ✔ **Names:**
  - Every node has a unique name.
  - Bones own the plain names (`thigh.L`).
  - Parts are named after their bone plus `-mesh` (`thigh.L-mesh`).
- **Rest pose:** model the character as it stands idle, with arms
  hanging, legs straight and facing -Y. The engine poses each joint as a
  turn *from* its rest pose, in the character's own axes, so a bone's roll
  and direction in Blender don't matter. See `Joint::posed`.

### Humanoids

✔ A model with a `pelvis` bone is a humanoid and has all of these bones:

| bone | parent | joint at |
|---|---|---|
| `pelvis` | (root) | the hips' center, ~0.98 m for a 1.88 m human |
| `torso` | `pelvis` | the waist |
| `head` | `torso` | the top of the neck |
| `upper_arm.L` / `.R` | `torso` | the shoulder |
| `forearm.L` / `.R` | `upper_arm` | the elbow |
| `hand.L` / `.R` | `forearm` | the wrist. `hand.R` holds weapons |
| `thigh.L` / `.R` | `pelvis` | the hip |
| `shin.L` / `.R` | `thigh` | the knee |
| `foot.L` / `.R` | `shin` | the ankle |

- ✔ The feet are on the ground and the body is centered on the origin.
- Extra bones are welcome; name them plainly: `tail`, `tail.001`, `jaw`,
  `ear.L`.
- `art/tools/facet_blender.py` has `HUMANOID` with joint positions for a
  1.88 m human. Move the heads to fit other builds.

### Creatures and props

- Creatures name their bones plainly (`body`, `neck`, `head`, `wing.L`,
  `tail.001`). The code that animates a creature is written against its
  bone names, so record them in the subject's `notes.md`.
- A static prop or item needs no armature.
