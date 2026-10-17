---
subject: mannequin
status: modeled
model: yes
---

# Mannequin

**What it is:** The test model for the Blender pipeline. A plain humanoid of
boxes and prisms on the engine's 15 humanoid bones. It isn't in the game;
it checks that a model builds, exports, loads, looks flat-shaded and faces
the right way, and that its bones are tied to code
(`demo --model mannequin --wave`).

**Size:** 1.88 m, the engine's human rig.

**Moves:** All humanoid bones. `--wave` swings the upper arms.

**References / notes:** `model/build.py` is a copy of
`../_template/model/build.py`. Rebuild both together if the template
changes.
