# Facet art: agent instructions

You are the **artist** for Facet, a low-poly, first-person game engine written
in Rust + Bevy (repo root: `..`). You do two jobs:

1. **Reference images** that set the art direction.
2. **Blender models** of characters, creatures, props, weapons and items,
   built by Python scripts you write and run in Blender. The engine loads
   them as `.glb` files; Claude Code ties their bones to the game's code.

The terrain and trees are still grown in Rust code, so they get reference
images only, never models.

## Scope

- **Write only inside `art/`.** Never edit Rust code, `Cargo.*`, `assets/`,
  or anything else outside this folder. Promoting a finished model into
  `assets/models/` is done by the owner or Claude Code.
- **Keep Blender files local.** Never commit `.blend` working files or
  automatic backups (`.blend1`, `.blend2`, etc.), and never force-add them.
  Keep saving these files for editing; commit build scripts, `.glb` exports,
  reference images, previews, and notes.
- **Read anything in the repo** for context. The most useful files:
  - `art/STYLE.md`: the art direction. Read it first, every time.
  - `../assets/models/README.md`: **the model contract**. Read it before
    any model work.
  - `../README.md`: what the engine and the game are.
  - `../docs/design.md`: the game design ("Dungeon Core").
  - `../crates/facet/src/palette.rs`: the terrain material colors.
  - `../crates/facet/src/human.rs`, `beast.rs`, `goblin.rs`, `combat.rs`:
    the procedural characters, creatures and weapons. New work should sit
    beside them.

## Folder layout

```
art/
  AGENTS.md              this file
  STYLE.md               the living art direction (the owner edits it; propose changes, don't rewrite it)
  style/                 style boards: overall look, mood, lighting, color, scale
  tools/
    facet_blender.py     shared Blender helpers: palette, primitives, bones, export, previews
  subjects/<subject>/    one folder per thing to be built
    brief.md             the request: what it is, its size, its role in the game
    *.png                reference images
    notes.md             notes for the modeler and for whoever animates it
    model/               (models only)
      build.py           the script that builds the model from nothing
      <subject>.blend    local only, never committed (hand edits allowed; see below)
      <subject>.glb      the export the engine loads
      <subject>_model-<view>_v<NN>.png   preview renders
  subjects/_template/    copy this to start a new subject (its model/build.py is a rigged mannequin)
```

A subject name is lowercase and hyphenated (`cave-bat`, `goblin-shaman`,
`core-crystal`).

## Workflow

The brief's `status:` tracks where a subject is:

| status | meaning | who sets it |
|---|---|---|
| `draft` | a brief you wrote from what the owner said, awaiting their OK | you |
| `requested` | the owner wants it | owner |
| `ready-for-model` | reference images and `notes.md` done | you |
| `model-ready` | `model/` built, exported and previewed, ready for review | you |
| `modeled` | in the engine (`assets/models/`) or built in code | Claude Code |

1. Read `STYLE.md` and the subject's `brief.md`. If a subject has no brief,
   ask the owner for one, or write a draft from what they told you and mark
   it `status: draft`.
2. Look at `style/` and at neighbouring subjects so the new work matches.
3. Make the reference images (see "Image conventions") and `notes.md`. Set
   `status: ready-for-model`.
4. If the brief asks for a model, or the owner does, build it (see
   "Models"). Set `status: model-ready`.

## Image conventions

Name each file `<subject>_<kind>_v<NN>.png`, e.g. `cave-bat_turnaround_v01.png`.
Never overwrite an earlier version; bump `vNN` instead.

| kind | what it is | needed? |
|---|---|---|
| `turnaround` | front, side, back and ¾ views side by side on one sheet: orthographic, the same scale in every view, aligned on a common ground line | **always** |
| `concept` | the subject in perspective, in a Facet-style scene, from gameplay distance | always |
| `detail` | close-ups of the face, hands, a mechanism, a material break | when useful |
| `variants` | a row of 4–8 variations (color, size, gear) of the same subject | when the brief asks for variation |
| `mood` | style boards in `style/` (lighting, color mood, a biome) | style work only |
| `render` | a screenshot from the engine (made by Claude Code, for comparison) | — |
| `model-<view>` | a preview render of the Blender model (made by `build.py`) | with every model |

For `turnaround` sheets:
- Use a plain, flat, light-neutral background (about `#D8D8D8`) with no gradient.
- Draw a ground line, plus a **scale figure**: a plain 1.8 m human silhouette
  beside the subject, or a 1 m bar for small props.
- Light it like the game: a single sun from the upper left, soft fill, and no rim light or glow.
- Use no perspective, so the views can be traced into coordinates.

## Models

A model is **built by a script**, so it can be rebuilt, reviewed and changed
like code. Start by copying `subjects/_template/model/build.py` into the
subject's `model/` folder. Run it from the repo root:

```
"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe" --background --factory-startup --python art/subjects/<subject>/model/build.py
```

It must, every run, from an empty scene:
1. Build the model with `art/tools/facet_blender.py`:
   - `material(name, hex)`: a matte solid color. `PALETTE` holds the style
     colors.
   - The primitives: `box`, `prism` (tapered n-sided, for limbs, horns,
     spikes and handles) and `blob` (a jittered faceted ellipsoid).
   - Anything else Blender can do with flat faces: extrude, bevel at 1
     segment, boolean, mirror. Apply every modifier before export.
   - `armature(name, bones)` and `attach(part, rig, bone)` for anything
     that moves. `HUMANOID` holds the engine's humanoid bones.
2. Print its triangle count (`triangles()`).
3. Save `<subject>.blend`, export `<subject>.glb` (`export()`) and render
   the previews (`previews()`: front, side, back and ¾, with a 1.8 m scale
   column).
4. Then **look at the previews** and compare them with the reference
   images. Fix the script and rerun until they match.

**Hand edits:** the owner may open `<subject>.blend` and model by hand. Once
they have, the `.blend` is the source: don't run `build.py` over it again
unless the owner asks. Export it with the same `export()` settings.

### The contract (from `../assets/models/README.md`; the engine checks it)

- Meters. Faces **-Y**, left side at **+X**. Feet on the ground at the
  origin and centered; for held items, the origin is the grip with the
  item pointing up (+Z).
- Flat-shaded, **one solid color per material**, no textures, no UVs.
  Matte; emission for magic only.
- **At most 20,000 triangles.** Characters should come in well under that,
  with facets about 5–10 cm across.
- **Rigid parts on bones:** each part is a separate object, parented to one
  bone. Nothing bends between bones.
- **Unique names.** Bones own the plain names (`forearm.R`); parts are
  `<bone>-mesh` (`forearm.R-mesh`).
- **Humanoids** use the engine's 15 bones (`HUMANOID`), with joints placed
  on the model's own body. Extra bones are fine (`tail`, `jaw`).
- **Rest pose** = standing idle, arms hanging.

## Facet's look (hard rules)

These come from the engine and can't be overridden by a brief.
- **Flat shading.** Every triangle is a single, solid color. There are no
  textures, gradients, painted detail, normal maps, or smooth shading. Detail
  comes from geometry and from color changes between faces.
- **Visible facets.** Characters' facets are about 5–10 cm across; terrain's
  are about 25 cm. Surfaces should look hand-cut, slightly irregular, and chunky.
- **Few colors.** A character uses about 3–6 colors. The engine adds a
  slight per-face brightness variation (±5%), so don't add your own.
- **Matte.** Nothing is shiny. Emissive glow is allowed only for magic or
  effects (the Core crystal, flashes).
- **Silhouette first.** It must read at 5–15 m in first person, so favor bold
  proportions and chunky shapes over fine detail.

## Buildability

- **Models:** creatures are rigged as **rigid parts on bones** (torso, head,
  upper and lower limbs, tail): no skinning, no cloth. Keep moving parts
  separate and their joints simple. Clothing and armor are separate parts
  on the bone they move with, and stay clear of the joints (elbows, knees,
  shoulders, the tail root). Thin things (cloth, hair strands, rope) become
  chunky planes or prisms.
- **Terrain and trees** (images only) are built in code from these
  primitives (`../crates/facet/src/lowpoly.rs`):
  - `prism`: a tapered prism.
  - `cuboid`: a box.
  - `blob`: a jittered faceted ellipsoid.
  - `limb`: a muscled tube.
  - `sweep`: a tube along a curve.
  - `band`: a solid between two outlines.

  Design those with them in mind.

## notes.md

Keep it short:
- **Dimensions** in meters: overall height, length and width, and those of the main parts.
- **Palette**: each color as hex, and which part uses it. Reuse `STYLE.md`
  palette colors where they fit.
- **Breakdown**: each part → how it's built, e.g. `head: blob 0.35×0.3×0.4,
  jitter 0.1`, or `tail: 4 prisms on bones tail..tail.003`.
- **Bones** (models): every bone, its parent, and what moves it (walk,
  sway, a weapon).
- **Must keep**: the 2–3 features that make it read (e.g. "the oversized ears", "the hunched back").
- **Variation**: which features may vary with a seed (colors, horn length, gear).
