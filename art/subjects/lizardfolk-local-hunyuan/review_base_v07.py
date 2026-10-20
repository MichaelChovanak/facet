"""Matching-camera raw comparison. No mesh cleanup, resizing or alignment."""
import bpy,json
from pathlib import Path
from mathutils import Vector
OUT=Path(r'C:\Users\mchov\code\facet\art\subjects\lizardfolk-local-hunyuan')
scene=bpy.data.scenes.new('Simplified_base_128_v07')
bpy.context.window.scene=scene
objects={}
for tag,file in [('before','lizardfolk-female_geometry_21_v04.glb'),('after','lizardfolk-female_geometry_21_v07.glb')]:
    before=set(scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(OUT/file))
    imported=[o for o in scene.objects if o not in before and o.type=='MESH']
    assert len(imported)==1
    ob=imported[0];ob.name='RAW_'+tag+'_female_v04';objects[tag]=ob
    # Flat shading is display-only; vertices and faces are untouched.
    for polygon in ob.data.polygons: polygon.use_smooth=False
    ob.hide_render=True
scene.render.engine='BLENDER_WORKBENCH'
sh=scene.display.shading;sh.light='STUDIO';sh.color_type='SINGLE';sh.single_color=(.63,.66,.64)
sh.show_shadows=True;sh.show_cavity=False;sh.show_object_outline=False;sh.background_type='WORLD'
scene.world=bpy.data.worlds.new('Raw-comparison-neutral');scene.world.color=(.22,.22,.22)
scene.view_settings.view_transform='Standard'
scene.render.resolution_percentage=100
data=bpy.data.cameras.new('RAW_comparison_camera');data.type='ORTHO'
cam=bpy.data.objects.new('RAW_comparison_camera',data);scene.collection.objects.link(cam);scene.camera=cam
views=[('front',(0,-1,0),(0,0,0),2.35),('side',(1,0,0),(0,0,0),2.35),('back',(0,1,0),(0,0,0),2.35),('three-quarter',(.65,-1,.10),(0,0,0),2.35),('face',(0,-1,0),(0,-.15,.67),.65),('torso',(.35,-1,.05),(0,0,.15),1.05),('leg',(0,-1,0),(-.2,0,-.55),.7)]
report={}
for tag,ob in objects.items():
    ob.hide_render=False
    for name,direction,center,scale in views:
        scene.render.resolution_x=800;scene.render.resolution_y=1000 if scale>1 else 800
        data.ortho_scale=scale;cam.location=Vector(center)+Vector(direction)*5
        cam.rotation_euler=(Vector(center)-cam.location).to_track_quat('-Z','Y').to_euler()
        scene.render.filepath=str(OUT/f'lizardfolk-base-{tag}_{name}_v07.png')
        bpy.ops.render.render(write_still=True)
    report[tag]={'vertices':len(ob.data.vertices),'triangles':sum(len(p.vertices)-2 for p in ob.data.polygons),'bounds_blender':[[min(v.co[i] for v in ob.data.vertices),max(v.co[i] for v in ob.data.vertices)] for i in range(3)]}
    ob.hide_render=True;ob.hide_set(True)
objects['after'].hide_render=False;objects['after'].hide_set(False)
data.ortho_scale=2.35;cam.location=(3,-5,.3);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler()
bpy.context.view_layer.objects.active=objects['after'];objects['after'].select_set(True)
for area in (bpy.context.screen.areas if bpy.context.screen else []):
    if area.type=='VIEW_3D':
        area.spaces.active.region_3d.view_location=(0,0,0)
        area.spaces.active.region_3d.view_distance=3
        area.spaces.active.region_3d.view_rotation=cam.rotation_euler.to_quaternion()
bpy.data.libraries.write(str(OUT/'lizardfolk-base-128-raw_v07.blend'),{scene},fake_user=True,compress=True)
(OUT/'base-bounds_v07.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))

