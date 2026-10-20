"""Preview, pose exercise, topology report and isolated Facet export."""
import bpy,bmesh,sys,json,math
from pathlib import Path
from mathutils import Vector,Quaternion
ROOT=Path(r'C:\Users\mchov\code\facet\art');OUT=ROOT/'subjects/lizardfolk-female/model'
sys.path.insert(0,str(ROOT/'tools'));import facet_blender as fb
scene=bpy.context.scene;rig=bpy.data.objects['FemaleLizardfolk_RIG']
scene.render.engine='BLENDER_WORKBENCH'
sh=scene.display.shading;sh.color_type='MATERIAL';sh.light='STUDIO';sh.show_shadows=True;sh.show_cavity=False;sh.show_object_outline=False
scene.world=bpy.data.worlds.new('Female-neutral-review');scene.world.color=fb.srgb('#D8D8D8');sh.background_type='WORLD'
scene.view_settings.view_transform='Standard'
scene.render.resolution_x=900;scene.render.resolution_y=1000;scene.render.resolution_percentage=100
camdata=bpy.data.cameras.new('Female-review-camera');camdata.type='ORTHO';camdata.ortho_scale=2.15
cam=bpy.data.objects.new('Female-review-camera',camdata);scene.collection.objects.link(cam);scene.camera=cam
def view(name,direction,center=(.07,.10,.91)):
    center=Vector(center);cam.location=center+Vector(direction)*5;cam.rotation_euler=(center-cam.location).to_track_quat('-Z','Y').to_euler()
    scene.render.filepath=str(OUT/('lizardfolk-female_'+name+'_v01.png'));bpy.ops.render.render(write_still=True)
for name,direction in [('front',(0,-1,0)),('side',(1,0,0)),('back',(0,1,0)),('three-quarter',(.65,-1,.10))]: view(name,direction)

mesh_objects=[o for o in scene.objects if o.type=='MESH']
rest={o.name:o.matrix_world.copy() for o in mesh_objects}
def pose(name,axis,angle):
    pb=rig.pose.bones[name];frame=pb.bone.matrix_local.to_quaternion()
    pb.rotation_mode='QUATERNION';pb.rotation_quaternion=frame.inverted()@Quaternion(Vector(axis),angle)@frame
for n,axis,angle in [('upper_arm.R',(0,1,0),.65),('forearm.R',(1,0,0),-1.0),('head',(0,0,1),.28),('thigh.L',(1,0,0),-.28),('shin.L',(1,0,0),.48),('tail',(0,0,1),.15),('tail.001',(0,0,1),-.25)]:pose(n,axis,angle)
bpy.context.view_layer.update()
movement={o.name:round(sum(abs(o.matrix_world[i][j]-rest[o.name][i][j]) for i in range(4) for j in range(4)),6) for o in mesh_objects}
view('pose-test',(.5,-1,.12))
for p in rig.pose.bones:p.rotation_quaternion=(1,0,0,0)
bpy.context.view_layer.update()

report={'source_triangles':324684,'triangles':fb.triangles(),'bones':list(rig.data.bones.keys()),'parts':{},'pose_matrix_changes':movement,'materials':[m.name for m in mesh_objects[0].data.materials]}
for o in mesh_objects:
    bm=bmesh.new();bm.from_mesh(o.data)
    report['parts'][o.name]={'triangles':len(o.data.polygons),'nonmanifold_edges':sum(not e.is_manifold for e in bm.edges),'bone':o.parent_bone,'parent_type':o.parent_type,'smooth_faces':sum(p.use_smooth for p in o.data.polygons)}
    bm.free()
assert report['triangles']<20000
assert all(p['nonmanifold_edges']==0 and p['smooth_faces']==0 and p['parent_type']=='BONE' for p in report['parts'].values())
bpy.ops.object.select_all(action='DESELECT')
for o in mesh_objects+[rig]:o.select_set(True)
bpy.context.view_layer.objects.active=rig
bpy.ops.export_scene.gltf(filepath=str(OUT/'lizardfolk-female_v01.glb'),export_format='GLB',use_selection=True,use_active_scene=True,export_yup=True,export_apply=True,export_texcoords=False,export_normals=True,export_materials='EXPORT',export_cameras=False,export_lights=False,export_animations=False,export_extras=False)
view('three-quarter',(.65,-1,.10))
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.shading.color_type='MATERIAL'
        area.spaces.active.region_3d.view_distance=3
        area.spaces.active.region_3d.view_location=(0,0,.95)
        area.spaces.active.region_3d.view_rotation=cam.rotation_euler.to_quaternion()
# A self-contained blend without the unrelated scenes in the live session.
bpy.data.libraries.write(str(OUT/'lizardfolk-female_v01.blend'),{scene},fake_user=True,compress=True)
(OUT/'validation_v01.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))
