"""Local two-plane shin correction. Raw, local dissolve, corrected+dissolved comparison."""
import bpy,bmesh,json,math
from pathlib import Path
from mathutils import Vector
from mathutils.bvhtree import BVHTree
OUT=Path(__file__).resolve().parent
plane_data=json.loads((OUT/'shin-planes_v01.json').read_text())
P,Q=[p['y_equals_ax_plus_bz_plus_c'] for p in plane_data['planes']]
def surface(co):
    x,y,z=co
    return max(P[0]*x+P[1]*z+P[2],Q[0]*x+Q[1]*z+Q[2])
def smooth(a,b,x):
    t=max(0,min(1,(x-a)/(b-a)));return t*t*(3-2*t)
def weight(co):
    x,y,z=co
    if not (-.27<x<-.115 and -.725<z<-.495 and y<-.5):return 0.
    wx=smooth(-.27,-.24,x)*(1-smooth(-.15,-.115,x))
    wz=smooth(-.725,-.675,z)*(1-smooth(-.55,-.495,z))
    wy=1-smooth(.01,.035,y-surface(co))
    return wx*wz*wy
def ridge_s(co):return (P[0]-Q[0])*co.x+(P[1]-Q[1])*co.z+P[2]-Q[2]
scene=bpy.data.scenes.new('Shin_ridge_trial_v01');bpy.context.window.scene=scene
bpy.ops.import_scene.gltf(filepath=str(OUT/'lizardfolk-female_geometry_21_v07.glb'))
raw=next(o for o in scene.objects if o.type=='MESH');raw.name='RAW_shin'
objects={'raw':raw};report={'planes':plane_data,'dissolve_degrees':10,'movement_limit':.015}
def audit(me):
    me.calc_loop_triangles();bm=bmesh.new();bm.from_mesh(me)
    r=dict(vertices=len(me.vertices),triangles=len(me.loop_triangles),boundary_edges=sum(e.is_boundary for e in bm.edges),nonmanifold_edges=sum(not e.is_manifold for e in bm.edges),degenerate_faces=sum(f.calc_area()<1e-12 for f in bm.faces))
    bm.free();return r
for tag in ['dissolve','corrected']:
    ob=raw.copy();ob.data=raw.data.copy();scene.collection.objects.link(ob);ob.name='SHIN_'+tag;objects[tag]=ob
    bm=bmesh.new();bm.from_mesh(ob.data);bm.normal_update()
    original=[(v, v.co.copy()) for v in bm.verts]
    stats={}
    if tag=='corrected':
        # Insert shared ridge vertices where the two plane equations are equal.
        selected=[f for f in bm.faces if all(weight(v.co)>0 for v in f.verts)]
        geom=set(selected)
        for f in selected:geom.update(f.edges);geom.update(f.verts)
        normal=Vector((P[0]-Q[0],0,P[1]-Q[1]));point=Vector((-(P[2]-Q[2])/(P[0]-Q[0]),0,0))
        cut=bmesh.ops.bisect_plane(bm,geom=list(geom),dist=1e-7,plane_co=point,plane_no=normal,clear_inner=False,clear_outer=False)
        stats['new_ridge_vertices']=sum(isinstance(g,bmesh.types.BMVert) for g in cut['geom_cut'])
        movements=[];capped=0;full=[]
        for v in bm.verts:
            w=weight(v.co)
            if w<=0:continue
            d=surface(v.co)-v.co.y
            if abs(d)>.015:capped+=1
            delta=w*max(-.015,min(.015,d));v.co.y+=delta;movements.append(abs(delta))
            if w>.999 and abs(d)<.015:full.append(v)
        stats.update(moved_vertices=sum(d>1e-8 for d in movements),max_vertex_movement=max(movements),movement_capped_vertices=capped,full_projection_vertices=len(full),max_full_projection_plane_residual=max((abs(v.co.y-surface(v.co)) for v in full),default=0),outside_original_vertices_unchanged=all((v.co-co).length<1e-9 for v,co in original if weight(co)==0))
        bm.normal_update()
    # Only operate on the shin patch; a frozen boundary keeps neighboring geometry intact.
    eligible={v for v in bm.verts if weight(v.co)>0}
    faces={f for f in bm.faces if all(v in eligible for v in f.verts)}
    edges=[e for e in bm.edges if all(f in faces for f in e.link_faces) and all(v in eligible for v in e.verts)]
    verts=[v for v in eligible if all(f in faces for f in v.link_faces)]
    for e in edges:
        if e.is_manifold and e.calc_face_angle()>math.radians(10):e.smooth=False
        if tag=='corrected' and all(abs(ridge_s(v.co))<1e-6 for v in e.verts):e.smooth=False
    stats['faces_in_local_region_before_dissolve']=len(faces)
    bmesh.ops.dissolve_limit(bm,angle_limit=math.radians(10),use_dissolve_boundaries=False,verts=verts,edges=edges,delimit={'SHARP','SEAM','MATERIAL'})
    bmesh.ops.triangulate(bm,faces=list(bm.faces),quad_method='BEAUTY',ngon_method='BEAUTY')
    bm.to_mesh(ob.data);bm.free();ob.data.update();stats.update(audit(ob.data));report[tag]=stats
report['raw']=audit(raw.data)
def bvh(me):
    me.calc_loop_triangles();return BVHTree.FromPolygons([v.co for v in me.vertices],[t.vertices[:] for t in me.loop_triangles],all_triangles=True)
def deviation(me,target):
    me.calc_loop_triangles();points=[v.co for v in me.vertices if -.28<v.co.x<-.1 and -.74<v.co.z<-.48 and v.co.y<-.45]
    points += [sum((me.vertices[i].co for i in t.vertices),Vector())/3 for t in me.loop_triangles if all(-.28<me.vertices[i].co.x<-.1 and -.74<me.vertices[i].co.z<-.48 and me.vertices[i].co.y<-.45 for i in t.vertices)]
    ds=[target.find_nearest(p)[3] for p in points]
    return dict(samples=len(ds),max=max(ds),rms=(sum(d*d for d in ds)/len(ds))**.5)
raw_tree=bvh(raw.data)
for tag in ['dissolve','corrected']:
    report[tag]['raw_to_result_local']=deviation(raw.data,bvh(objects[tag].data))
    report[tag]['result_to_raw_local']=deviation(objects[tag].data,raw_tree)
for ob in objects.values():
    for p in ob.data.polygons:p.use_smooth=False
    ob.hide_render=True
scene.render.engine='BLENDER_WORKBENCH';sh=scene.display.shading
sh.light='STUDIO';sh.color_type='SINGLE';sh.single_color=(.63,.66,.64);sh.show_shadows=True;sh.show_cavity=False;sh.show_object_outline=False;sh.background_type='WORLD'
scene.world=bpy.data.worlds.new('Shin_neutral');scene.world.color=(.22,.22,.22);scene.view_settings.view_transform='Standard'
data=bpy.data.cameras.new('Shin_camera');data.type='ORTHO';cam=bpy.data.objects.new('Shin_camera',data);scene.collection.objects.link(cam);scene.camera=cam
views=[('front',(0,-1,.02),(-.20,-.64,-.60),.36),('oblique',(-.7,-1,.08),(-.20,-.64,-.60),.36),('side',(-1,-.3,.02),(-.20,-.64,-.60),.36),('body',(.65,-1,.1),(0,0,0),2.35)]
for tag,ob in objects.items():
    ob.hide_render=False
    for name,direction,center,scale in views:
        scene.render.resolution_x=900;scene.render.resolution_y=1000;scene.render.resolution_percentage=100
        data.ortho_scale=scale;cam.location=Vector(center)+Vector(direction)*5;cam.rotation_euler=(Vector(center)-cam.location).to_track_quat('-Z','Y').to_euler()
        scene.render.filepath=str(OUT/f'shin-ridge-{tag}_{name}_v01.png');bpy.ops.render.render(write_still=True)
    ob.hide_render=True;ob.hide_set(True)
clean=objects['corrected'];clean.hide_render=False;clean.hide_set(False)
for o in scene.objects:o.select_set(False)
clean.select_set(True);bpy.context.view_layer.objects.active=clean
data.ortho_scale=.4;cam.location=Vector((-.2,-.64,-.60))+Vector((-.7,-1,.08))*5;cam.rotation_euler=(Vector((-.2,-.64,-.60))-cam.location).to_track_quat('-Z','Y').to_euler()
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.region_3d.view_location=(-.2,-.64,-.6);area.spaces.active.region_3d.view_distance=.65;area.spaces.active.region_3d.view_rotation=cam.rotation_euler.to_quaternion()
bpy.data.libraries.write(str(OUT/'lizardfolk-shin-ridge_v01.blend'),{scene},fake_user=True,compress=True)
bpy.ops.export_scene.gltf(filepath=str(OUT/'lizardfolk-shin-ridge_v01.glb'),export_format='GLB',use_selection=True,use_active_scene=True,export_texcoords=False,export_normals=True,export_materials='NONE',export_animations=False,export_cameras=False,export_lights=False)
(OUT/'shin-ridge-validation_v01.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
