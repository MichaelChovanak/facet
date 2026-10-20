import bpy
from pathlib import Path
OUT=Path(r'C:/Users/mchov/code/facet/art/subjects/lizardfolk-local-hunyuan')
for ver in ['v03','v04']:
    with bpy.data.libraries.load(str(OUT/f'lizardfolk-base-cleanup_{ver}.blend')) as (src,dst): dst.scenes=src.scenes
    scene=dst.scenes[0];bpy.context.window.scene=scene
    for o in scene.objects: o.select_set(False)
    clean=next(o for o in scene.objects if o.type=='MESH' and o.name.startswith('SM_'))
    clean.hide_set(False);clean.select_set(True);bpy.context.view_layer.objects.active=clean
    bpy.ops.export_scene.gltf(filepath=str(OUT/f'lizardfolk-base-cleanup_{ver}.glb'),export_format='GLB',use_selection=True,use_active_scene=True,export_texcoords=False,export_normals=True,export_materials='NONE',export_animations=False,export_cameras=False,export_lights=False)
