"""Whole-body plane fitting followed by 15-degree planar dissolve of simplified raw v07, with matching-camera QA."""
import bpy,json,bmesh,math,numpy as np
from mathutils.bvhtree import BVHTree
from pathlib import Path
from mathutils import Vector
OUT=Path(r'C:\Users\mchov\code\facet\art\subjects\lizardfolk-local-hunyuan')
assert not (OUT/'lizardfolk-body-ridge_v03.blend').exists(), 'Do not overwrite review artifacts'
scene=bpy.data.scenes.new('Whole_body_ridge_v03')
bpy.context.window.scene=scene
objects={}
for tag,file in [('21','lizardfolk-female_geometry_21_v07.glb')]:
    before=set(scene.objects)
    bpy.ops.import_scene.gltf(filepath=str(OUT/file))
    imported=[o for o in scene.objects if o not in before and o.type=='MESH']
    assert len(imported)==1
    ob=imported[0];ob.name='RAW_'+tag+'_female_v07';objects[tag]=ob
    # Geometry and imported normals remain unchanged. Workbench gray is display-only.
    ob.hide_render=True
raw=objects.pop('21');raw.name='RAW_128_before_cleanup'
clean=raw.copy();clean.data=raw.data.copy();scene.collection.objects.link(clean);clean.name='BODY_plane_ridge_corrected'
fit=np.load(OUT/'body-ridge-fit_v02.npz')
assert len(raw.data.vertices)==len(fit['vertices'])
assert np.max(np.abs(np.array([v.co[:] for v in raw.data.vertices])-fit['raw_vertices']))<1e-6
for vert,co in zip(clean.data.vertices,fit['vertices']):vert.co=co
objects={'before':raw,'after':clean}
def audit(mesh):
    mesh.calc_loop_triangles()
    bm=bmesh.new();bm.from_mesh(mesh)
    result={'vertices':len(mesh.vertices),'polygons':len(mesh.polygons),'triangles':len(mesh.loop_triangles),'boundary_edges':sum(e.is_boundary for e in bm.edges),'nonmanifold_edges':sum(not e.is_manifold for e in bm.edges),'loose_vertices':sum(not v.link_edges for v in bm.verts)}
    bm.free();return result
before=audit(raw.data)
bm=bmesh.new();bm.from_mesh(clean.data)
bm.normal_update()
protected_ridges=sum(e.is_manifold and e.calc_face_angle()>math.radians(15) for e in bm.edges)
for e in bm.edges:
    if e.is_manifold and e.calc_face_angle()>math.radians(15): e.smooth=False
bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(15),use_dissolve_boundaries=False,verts=list(bm.verts),edges=list(bm.edges),delimit={'MATERIAL','SEAM','SHARP','UV'})
post_dissolve_polygons=len(bm.faces)
bmesh.ops.triangulate(bm,faces=list(bm.faces),quad_method="BEAUTY",ngon_method="BEAUTY")
bm.to_mesh(clean.data);bm.free();clean.data.update()
for ob in (raw,clean):
    for p in ob.data.polygons: p.use_smooth=False
after=audit(clean.data)
def tree(mesh):
    mesh.calc_loop_triangles()
    return BVHTree.FromPolygons([v.co for v in mesh.vertices],[tuple(t.vertices) for t in mesh.loop_triangles],all_triangles=True)
def deviation(mesh,target):
    distances=[]
    for v in mesh.vertices:
        hit=target.find_nearest(v.co)
        if hit:distances.append(hit[3])
    for t in mesh.loop_triangles:
        center=sum((mesh.vertices[i].co for i in t.vertices),Vector())/3
        hit=target.find_nearest(center)
        if hit:distances.append(hit[3])
    return {'samples':len(distances),'max':max(distances),'rms':(sum(d*d for d in distances)/len(distances))**.5}
qa={'protected_ridges_over_15deg':protected_ridges,'post_dissolve_polygons':post_dissolve_polygons,'explicitly_triangulated_for_export_and_review':True,'angle_degrees':15,'before':before,'after':after,'before_to_after':deviation(raw.data,tree(clean.data)),'after_to_before':deviation(clean.data,tree(raw.data))}
original_coords={tuple(v.co) for v in raw.data.vertices}
qa['fit_report']=json.loads((OUT/'body-ridge-fit_v02.json').read_text())
(OUT/'body-ridge-validation_v03.json').write_text(json.dumps(qa,indent=2))
print(json.dumps(qa,indent=2))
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
        scene.render.filepath=str(OUT/f'body-ridge-{tag}_{name}_v03.png')
        bpy.ops.render.render(write_still=True)
    report[tag]={'vertices':len(ob.data.vertices),'triangles':sum(len(p.vertices)-2 for p in ob.data.polygons),'bounds_blender':[[min(v.co[i] for v in ob.data.vertices),max(v.co[i] for v in ob.data.vertices)] for i in range(3)]}
    ob.hide_render=True;ob.hide_set(True)
objects['after'].hide_render=False;objects['after'].hide_set(False)
data.ortho_scale=2.35;cam.location=(3,-5,.3);cam.rotation_euler=(-cam.location).to_track_quat('-Z','Y').to_euler()
bpy.context.view_layer.objects.active=objects['after'];objects['after'].select_set(True)
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.region_3d.view_location=(0,0,0)
        area.spaces.active.region_3d.view_distance=3
        area.spaces.active.region_3d.view_rotation=cam.rotation_euler.to_quaternion()
bpy.data.libraries.write(str(OUT/'lizardfolk-body-ridge_v03.blend'),{scene},fake_user=True,compress=True)
(OUT/'body-ridge-bounds_v03.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))

# Export only the cleaned geometry, preserving source transform and scale.
for ob in scene.objects: ob.select_set(False)
clean.hide_set(False);clean.select_set(True);bpy.context.view_layer.objects.active=clean
bpy.ops.export_scene.gltf(filepath=str(OUT/'lizardfolk-body-ridge_v03.glb'),export_format='GLB',use_selection=True,use_active_scene=True,export_texcoords=False,export_normals=True,export_materials='NONE',export_animations=False,export_cameras=False,export_lights=False)
