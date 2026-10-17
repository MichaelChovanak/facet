"""Shared helpers for building Facet models in Blender, headless.

A subject's `model/build.py` imports this, builds its model from scratch,
saves the .blend, exports the .glb and renders previews:

    blender --background --factory-startup --python art/subjects/<subject>/model/build.py

Everything here follows the engine's model contract
(`assets/models/README.md`): meters, the model facing -Y with its left
side at +X, its feet on the ground at the origin, flat-shaded faces in
solid palette colors, and (for anything that moves) rigid parts parented
to named bones.
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

# Colors from art/STYLE.md, by name. Use these where they fit; add a
# subject's own colors with `material(name, hex)`.
PALETTE = {
    "grass": "#73A84F",
    "dirt": "#876342",
    "stone": "#949196",
    "rock": "#807D85",
    "sand": "#E3CF94",
    "snow": "#F0F5FC",
    "wood": "#A17345",
    "wood-dark": "#855936",
    "brick": "#B25C47",
    "bark": "#75573D",
    "palm-bark": "#A38761",
    "needles": "#367045",
    "leaves": "#66993B",
    "thatch": "#8C9445",
    "ink": "#121012",
    "ivory": "#E6DBB8",
}

# Light-neutral turnaround background (art/AGENTS.md).
BACKGROUND = "#D8D8D8"


def srgb(hex_color):
    """'#RRGGBB' as linear RGB (what Blender's color inputs take)."""
    h = hex_color.lstrip("#")
    out = []
    for i in (0, 2, 4):
        c = int(h[i : i + 2], 16) / 255.0
        out.append(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4)
    return tuple(out)


def reset():
    """An empty scene, nothing left over from Blender's startup file."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.unit_settings.system = "METRIC"
    bpy.context.scene.unit_settings.scale_length = 1.0


def material(name, hex_color=None, emissive=None):
    """A matte solid-color material. `hex_color` defaults to the PALETTE
    entry called `name`. `emissive` ('#RRGGBB') makes it glow (magic and
    effects only)."""
    hex_color = hex_color or PALETTE[name]
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    if mat.node_tree is None:
        mat.use_nodes = True
    bsdf = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    color = (*srgb(hex_color), 1.0)
    bsdf.inputs["Base Color"].default_value = color
    bsdf.inputs["Roughness"].default_value = 1.0
    bsdf.inputs["Metallic"].default_value = 0.0
    if emissive:
        bsdf.inputs["Emission Color"].default_value = (*srgb(emissive), 1.0)
        bsdf.inputs["Emission Strength"].default_value = 1.0
    mat.diffuse_color = color  # (what the previews show)
    return mat


def _object(name, bm, mat):
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = False
    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def _place(bm, matrix):
    bmesh.ops.transform(bm, matrix=matrix, verts=bm.verts)


def box(name, center, size, mat, rotation=None):
    """A box `size` (x, y, z) m across, centered on `center`, optionally
    turned by `rotation` (a mathutils Euler or Quaternion)."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    _place(bm, Matrix.Diagonal((*size, 1.0)))
    if rotation is not None:
        _place(bm, rotation.to_matrix().to_4x4())
    _place(bm, Matrix.Translation(Vector(center)))
    return _object(name, bm, mat)


def prism(name, a, b, ra, rb, sides, mat, squash=1.0):
    """A tapered prism from `a` (radius `ra`) to `b` (radius `rb`) with
    `sides` flat sides and capped ends; `squash` flattens its cross-section
    (limbs, horns, spikes, handles: rb = 0 for a point)."""
    a, b = Vector(a), Vector(b)
    bm = bmesh.new()
    length = (b - a).length
    bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=sides, radius1=ra, radius2=max(rb, 1e-4), depth=length)
    _place(bm, Matrix.Diagonal((1.0, squash, 1.0, 1.0)))
    turn = (b - a).to_track_quat("Z", "Y").to_matrix().to_4x4()
    _place(bm, Matrix.Translation((a + b) / 2) @ turn)
    return _object(name, bm, mat)


def blob(name, center, radii, mat, jitter=0.08, seed=0):
    """A faceted ellipsoid (80 faces), its corners nudged by up to
    `jitter` of its size for a hand-cut look (heads, rocks, bellies)."""
    rng = random.Random(seed)
    bm = bmesh.new()
    bmesh.ops.create_icosphere(bm, subdivisions=2, radius=1.0)
    for v in bm.verts:
        v.co *= 1.0 + rng.uniform(-jitter, jitter)
    _place(bm, Matrix.Translation(Vector(center)) @ Matrix.Diagonal((*radii, 1.0)))
    return _object(name, bm, mat)


def armature(name, bones):
    """An armature from `bones`: (name, head, tail, parent or None). A
    bone's head is its pivot, the joint the engine turns it about."""
    data = bpy.data.armatures.new(name)
    rig = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    for bone, head, tail, parent in bones:
        eb = data.edit_bones.new(bone)
        eb.head, eb.tail = Vector(head), Vector(tail)
        if parent:
            eb.parent = data.edit_bones[parent]
            eb.use_connect = False
    bpy.ops.object.mode_set(mode="OBJECT")
    return rig


def attach(obj, rig, bone):
    """Hang a part rigidly on a bone (it moves with it, unbent), where it
    already is."""
    world = obj.matrix_world.copy()
    obj.parent = rig
    obj.parent_type = "BONE"
    obj.parent_bone = bone
    bpy.context.view_layer.update()
    obj.matrix_world = world


def triangles():
    """Triangles in the scene's meshes (the budget counts these)."""
    total = 0
    for obj in bpy.context.scene.objects:
        if obj.type == "MESH":
            total += sum(len(p.vertices) - 2 for p in obj.data.polygons)
    return total


def save(blend_path):
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path))


def export(glb_path):
    """The .glb the engine loads: +Y up, meters, materials, bones, and
    nothing it doesn't use (no UVs, cameras, lights or animation)."""
    bpy.ops.export_scene.gltf(
        filepath=str(glb_path),
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_texcoords=False,
        export_normals=True,
        export_materials="EXPORT",
        export_cameras=False,
        export_lights=False,
        export_animations=False,
        export_extras=False,
    )


def previews(out_dir, subject, version=1, scale_figure=True):
    """Orthographic renders of the model from the front, side, back and
    three-quarter, on the turnaround background with a 1.8 m scale column
    beside it: `<subject>_model-<view>_v<NN>.png` in `out_dir`."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    shading = scene.display.shading
    shading.light = "STUDIO"
    shading.color_type = "MATERIAL"
    shading.show_object_outline = False
    world = bpy.data.worlds.new("preview")
    world.color = srgb(BACKGROUND)
    scene.world = world
    scene.render.resolution_x = 1024
    scene.render.resolution_y = 1024
    scene.render.film_transparent = False
    scene.view_settings.view_transform = "Standard"

    lo, hi = _bounds()
    figure = None
    if scale_figure:
        x = lo.x - 0.5
        figure = box("__scale", (x, 0.0, 0.9), (0.3, 0.2, 1.8), material("__scale", "#7A7A7A"))
        lo.x = x - 0.2
        hi.z = max(hi.z, 1.8)
    center = (lo + hi) / 2
    size = max(hi.x - lo.x, hi.y - lo.y, hi.z - lo.z) * 1.15

    cam_data = bpy.data.cameras.new("preview")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = size
    cam = bpy.data.objects.new("preview", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    views = {
        "front": Vector((0, -1, 0)),
        "side": Vector((1, 0, 0)),
        "back": Vector((0, 1, 0)),
        "three-quarter": Vector((0.7, -1, 0.15)).normalized(),
    }
    out_dir = Path(out_dir)
    for view, direction in views.items():
        cam.location = center + direction * 20
        cam.rotation_euler = (-direction).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = str(out_dir / f"{subject}_model-{view}_v{version:02d}.png")
        bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)
    if figure is not None:
        bpy.data.objects.remove(figure)


def _bounds():
    lo = Vector((math.inf,) * 3)
    hi = Vector((-math.inf,) * 3)
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH":
            continue
        for corner in obj.bound_box:
            p = obj.matrix_world @ Vector(corner)
            lo = Vector(map(min, lo, p))
            hi = Vector(map(max, hi, p))
    return lo, hi


def subject_paths(build_file):
    """(subject name, its model/ folder) for a build script at
    art/subjects/<subject>/model/build.py."""
    model_dir = Path(build_file).resolve().parent
    return model_dir.parent.name, model_dir


# The humanoid bones the engine knows (assets/models/README.md), in Blender
# space for a 1.88 m human (the engine's own rig): name, head (the joint),
# tail, parent. Characters of another size or build move the heads to fit.
HUMANOID = [
    ("pelvis", (0, 0, 0.98), (0, 0, 1.04), None),
    ("torso", (0, 0, 1.04), (0, 0, 1.61), "pelvis"),
    ("head", (0, 0, 1.61), (0, 0, 1.85), "torso"),
    ("upper_arm.L", (0.255, 0, 1.5), (0.255, 0, 1.2), "torso"),
    ("forearm.L", (0.255, 0, 1.2), (0.255, 0, 0.95), "upper_arm.L"),
    ("hand.L", (0.255, 0, 0.95), (0.255, 0, 0.85), "forearm.L"),
    ("upper_arm.R", (-0.255, 0, 1.5), (-0.255, 0, 1.2), "torso"),
    ("forearm.R", (-0.255, 0, 1.2), (-0.255, 0, 0.95), "upper_arm.R"),
    ("hand.R", (-0.255, 0, 0.95), (-0.255, 0, 0.85), "forearm.R"),
    ("thigh.L", (0.088, 0, 0.96), (0.088, 0, 0.48), "pelvis"),
    ("shin.L", (0.088, 0, 0.48), (0.088, 0, 0.06), "thigh.L"),
    ("foot.L", (0.088, 0, 0.06), (0.088, -0.14, 0.02), "shin.L"),
    ("thigh.R", (-0.088, 0, 0.96), (-0.088, 0, 0.48), "pelvis"),
    ("shin.R", (-0.088, 0, 0.48), (-0.088, 0, 0.06), "thigh.R"),
    ("foot.R", (-0.088, 0, 0.06), (-0.088, -0.14, 0.02), "shin.R"),
]


def main_args():
    """Arguments after `--` on Blender's command line."""
    return sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
