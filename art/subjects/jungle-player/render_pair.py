"""Make a comparison portrait directly from the two shipping-format GLBs."""
from math import radians
from pathlib import Path
import sys

import bpy
from mathutils import Matrix, Vector

here = Path(__file__).resolve().parent
art = here.parents[1]
sys.path.insert(0, str(art / "tools"))
import facet_blender as fb


def face(obj, target):
    obj.rotation_euler = (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()


fb.reset()
scene = bpy.context.scene
for subject, offset, angle in (("coral-runner", -.5, 24), ("canopy-gatherer", .55, 22)):
    path = here.parent / subject / "model" / f"{subject}.glb"
    before = set(scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(path), disable_bone_shape=True)
    bpy.context.view_layer.update()
    for ob in set(scene.objects) - before:
        if ob.parent is None:
            ob.matrix_world = Matrix.Translation((offset, 0, 0)) @ Matrix.Rotation(
                radians(angle), 4, "Z"
            ) @ ob.matrix_world

# A single warm ground plane continues past the bounds of the orthographic view.
bpy.ops.mesh.primitive_plane_add(size=300, location=(0, 0, -.001))
bpy.context.object.data.materials.append(fb.material("sand", "#EDDAC0"))
world = bpy.data.worlds.new("Soft fill")
scene.world = world
world.use_nodes = True
background = world.node_tree.nodes.get("Background")
background.inputs["Color"].default_value = (1, .965, .93, 1)
background.inputs["Strength"].default_value = .71

bpy.ops.object.light_add(type="SUN", location=(-3, -5, 5))
sun = bpy.context.object
sun.data.energy = 1.52
sun.data.angle = radians(14)
face(sun, (0, 0, .9))
bpy.ops.object.camera_add(location=(0, -8, 1.58))
scene.camera = camera = bpy.context.object
camera.data.type = "ORTHO"
camera.data.ortho_scale = 2.56
face(camera, (0, 0, 1.015))
scene.render.engine = "CYCLES"
scene.cycles.samples = 16
scene.cycles.max_bounces = 3
scene.cycles.use_denoising = True
scene.view_settings.view_transform = "Standard"
scene.render.image_settings.file_format = "PNG"
scene.render.resolution_x, scene.render.resolution_y = 1536, 1344
if "--draft" in fb.main_args():
    out = art / ".tools" / "jungle-player" / "studio.png"
    scene.render.resolution_percentage = 55
    scene.cycles.samples = 6
else:
    version = 1
    while (out := here / f"jungle-player_model-pair_v{version:02d}.png").exists():
        version += 1
scene.render.filepath = str(out)
bpy.ops.render.render(write_still=True)
