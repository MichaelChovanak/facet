"""Template model build: a rigged mannequin showing the contract.

Copy this folder into a new subject and replace the parts. Run from the
repo root:

    blender --background --factory-startup --python art/subjects/<subject>/model/build.py

It writes, next to this file: <subject>.blend, <subject>.glb and the
<subject>_model-<view>_v01.png previews.

Conventions (assets/models/README.md has the full contract):
- Meters. The model faces -Y (Blender's front view looks at its face), its
  left side at +X, its feet on the ground at the origin.
- Every part a separate flat-shaded mesh in one solid palette color.
- Anything that moves: an armature with the engine's bone names, each part
  parented rigidly to one bone (`attach`), no deforming weights.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
import facet_blender as fb  # noqa: E402

subject, out = fb.subject_paths(__file__)
fb.reset()

skin = fb.material("skin", "#C9A27E")
cloth = fb.material("cloth", "#4F6B8C")
dark = fb.material("boots", "#3A2E26")
mark = fb.material("ink")

rig = fb.armature("rig", fb.HUMANOID)
bones = {name: (head, tail) for name, head, tail, _ in fb.HUMANOID}


# Parts are named after their bone plus "-mesh" (every node name in the
# model must be unique, and bones own the plain names).
fb.attach(fb.box("pelvis-mesh", (0, 0, 0.96), (0.34, 0.22, 0.18), cloth), rig, "pelvis")
fb.attach(fb.box("torso-mesh", (0, 0, 1.32), (0.42, 0.24, 0.52), cloth), rig, "torso")
fb.attach(fb.blob("head-mesh", (0, 0, 1.73), (0.1, 0.11, 0.12), skin, seed=1), rig, "head")
# The nose, so which way it faces is plain (-Y).
fb.attach(fb.prism("nose-mesh", (0, -0.1, 1.73), (0, -0.15, 1.71), 0.025, 0.0, 4, mark), rig, "head")
for side, x in (("L", 1), ("R", -1)):
    for bone, r0, r1, mat in (("upper_arm", 0.055, 0.045, cloth), ("forearm", 0.045, 0.035, skin), ("thigh", 0.085, 0.065, cloth), ("shin", 0.06, 0.045, cloth)):
        name = f"{bone}.{side}"
        head, tail = bones[name]
        fb.attach(fb.prism(f"{name}-mesh", head, tail, r0, r1, 6, mat), rig, name)
    hand, foot = f"hand.{side}", f"foot.{side}"
    fb.attach(fb.blob(f"{hand}-mesh", (0.255 * x, 0, 0.9), (0.045, 0.04, 0.055), skin, seed=2), rig, hand)
    fb.attach(fb.box(f"{foot}-mesh", (0.088 * x, -0.05, 0.04), (0.11, 0.26, 0.08), dark), rig, foot)

print(f"{subject}: {fb.triangles()} triangles")
fb.save(out / f"{subject}.blend")
fb.export(out / f"{subject}.glb")
fb.previews(out, subject)
