"""Matching-camera raw comparison. No mesh cleanup, resizing or alignment."""
import bpy,json
from pathlib import Path
from mathutils import Vector
OUT=Path(r'C:\Users\mchov\code\facet\art\subjects\lizardfolk-local-hunyuan')
scene=bpy.data.scenes.new('Female_Raw_Mini_Full_21_v01')
bpy.context.window.scene=scene
objects={}
for tag,file in [('mini','lizardfolk-female_geometry_v01.glb'),('full','lizardfolk-female_geometry_full_v01.glb'),('21','lizardfolk-female_geometry_21_v01.glb')]:
    before=set(scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(OUT/file))
    imported=[o for o in scene.objects if o not in before and o.type=='MESH']
    assert len(imported)==1
    ob=imported[0];ob.name='RAW_'+tag+'_female_v01';objects[tag]=ob
    # Geometry and imported normals remain unchanged. Workbench gray is display-only.
    ob.hide_render=True
scene.render.engine='BLENDER_WORKBENCH'
sh=scene.display.shading;sh.light='STUDIO';sh.color_type='SINGLE';sh.single_color=(.63,.66,.64)
sh.show_shadows=True;sh.show_cavity=True;sh.show_object_outline=False;sh.background_type='WORLD'
scene.world=bpy.data.worlds.new('Raw-comparison-neutral');scene.world.color=(.22,.22,.22)
scene.view_settings.view_transform='Standard'
scene.render.resolution_percentage=100
data=bpy.data.cameras.new('RAW_comparison_camera');data.type='ORTHO'
cam=bpy.data.objects.new('RAW_comparison_camera',data);scene.collection.objects.link(cam);scene.camera=cam
views=[('front',(0,-1,0),(0,0,0),2.35),('side',(1,0,0),(0,0,0),2.35),('back',(0,1,0),(0,0,0),2.35),('three-quarter',(.65,-1,.10),(0,0,0),2.35),('face',(0,-1,0),(-.07,-.1,.79),.65),('hands',(0,-1,0),(-.53,-.1,-.09),.53)]
report={}
for tag,ob in objects.items():
    ob.hide_render=False
    for name,direction,center,scale in (views if tag=='21' else []):
        scene.render.resolution_x=800;scene.render.resolution_y=1000 if scale>1 else 800
        data.ortho_scale=scale;cam.location=Vector(center)+Vector(direction)*5
        cam.rotation_euler=(Vector(center)-cam.location).to_track_quat('-Z','Y').to_euler()
        scene.render.filepath=str(OUT/f'lizardfolk-raw-{tag}_{name}_v01.png')
        bpy.ops.render.render(write_still=True)
    report[tag]={'vertices':len(ob.data.vertices),'triangles':sum(len(p.vertices)-2 for p in ob.data.polygons),'bounds_blender':[[min(v.co[i] for v in ob.data.vertices),max(v.co[i] for v in ob.data.vertices)] for i in range(3)]}
    ob.hide_render=True;ob.hide_set(True)
objects['21'].hide_render=False;objects['21'].hide_set(False)
data.ortho_scale=2.35;cam.location=(3,-5,.3);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler()
bpy.context.view_layer.objects.active=objects['21'];objects['21'].select_set(True)
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.region_3d.view_location=(0,0,0)
        area.spaces.active.region_3d.view_distance=3
        area.spaces.active.region_3d.view_rotation=cam.rotation_euler.to_quaternion()
bpy.data.libraries.write(str(OUT/'lizardfolk-raw-comparison-21_v01.blend'),{scene},fake_user=True,compress=True)
(OUT/'raw-comparison-21_v01.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))
