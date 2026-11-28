"""Art-only port of Facet mesher::march using its current Rust triangle table."""
import bpy,numpy as np,re,json,time,hashlib
from pathlib import Path
from mathutils.bvhtree import BVHTree
from mathutils import Vector
P=Path(__file__).resolve().parent
ROOT=P.parents[2]
source=P/'lizardfolk-female_geometry_21_v07.glb'
assert not (P/'lizardfolk-marching-grid_v03.blend').exists()
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.import_scene.gltf(filepath=str(source));raw=next(o for o in bpy.context.scene.objects if o.type=='MESH');raw.name='Raw_128'
v=np.array([p.co[:] for p in raw.data.vertices]);f=np.array([p.vertices[:] for p in raw.data.polygons]);raw.data.calc_loop_triangles();f=np.array([t.vertices[:] for t in raw.data.loop_triangles])
bvh=BVHTree.FromPolygons(v.tolist(),f.tolist(),all_triangles=True)
tablefile=ROOT/'crates/facet/src/tables.rs'
text=tablefile.read_text();rows=re.findall(r'\[\s*(-?\d+(?:\s*,\s*-?\d+){15})\s*\]',text)
table=np.array([[int(x) for x in row.split(',')] for row in rows]);assert table.shape==(256,16)
corners=np.array([(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)])
edges=[(0,1),(1,2),(2,3),(3,0),(4,5),(5,6),(6,7),(7,4),(0,4),(1,5),(2,6),(3,7)]
objects={'raw':raw};report={'source':source.name,'source_sha256':hashlib.sha256(source.read_bytes()).hexdigest(),'table_sha256':hashlib.sha256(tablefile.read_bytes()).hexdigest(),'method':'Python geometry port of Facet mesher::march, float density, interpolation 1; no dissolve','variants':{}}
def extract(field,origin,h):
 dims=np.array(field.shape)-1;cases=np.zeros(dims,dtype=np.uint16)
 for i,c in enumerate(corners):cases|=((field[c[0]:c[0]+dims[0],c[1]:c[1]+dims[1],c[2]:c[2]+dims[2]]>0).astype(np.uint16)<<i)
 verts=[];faces=[];cache={};dropped=0
 for cell in np.argwhere((cases>0)&(cases<255)):
  coords=cell+corners;values=field[tuple(coords.T)];row=table[cases[tuple(cell)]];ids={}
  for e in set(row[row>=0]):
   a,b=edges[e];pa=coords[a];pb=coords[b];key=tuple(sorted((tuple(pa),tuple(pb))))
   if key not in cache:
    t=np.clip(values[a]/(values[a]-values[b]),0,1);cache[key]=len(verts);verts.append(origin+(pa+(pb-pa)*t)*h)
   ids[e]=cache[key]
  for i in range(0,16,3):
   if row[i]<0:break
   tri=[ids[row[i]],ids[row[i+2]],ids[row[i+1]]];a,b,c=[verts[k] for k in tri];normal=np.cross(b-a,c-a)
   if normal@normal<1e-14:dropped+=1;continue
   faces.append(tri)
 return np.array(verts),np.array(faces),dropped
for h in [.045]:
 start=time.time();origin=(np.floor(v.min(0)/h)-2)*h;dims=np.ceil((v.max(0)-origin)/h).astype(int)+2
 axes=[origin[i]+np.arange(dims[i]+1)*h for i in range(3)];inside=np.zeros(tuple(dims+1),bool);odd=0
 # Ray parity against the closed source surface. Sample all X values on each grid line.
 for iy,y in enumerate(axes[1]):
  for iz,z in enumerate(axes[2]):
   ray=Vector((float(origin[0]-h),float(y),float(z)));crossings=[]
   for _ in range(100):
    hit,normal,index,distance=bvh.ray_cast(ray,Vector((1,0,0)))
    if hit is None:break
    crossings.append(hit.x);ray=hit+Vector((1e-6,0,0))
   if len(crossings)%2:odd+=1
   if crossings:inside[:,iy,iz]=(np.searchsorted(crossings,axes[0],side='right')%2)==1
 field=np.empty(tuple(dims+1),np.float32)
 for idx in np.ndindex(field.shape):
  p=origin+np.array(idx)*h;distance=bvh.find_nearest(Vector(p))[3];field[idx]=max(distance,1e-9)*(1 if inside[idx] else -1)
 assert not any(np.any(np.take(inside,k,axis=a)) for a in range(3) for k in [0,-1])
 for mode in (['sdf','binary'] if h==.05 else ['sdf']):
  tag=f'{int(round(h*1000)):03d}mm_{mode}';vv,ff,dropped=extract(field if mode=='sdf' else np.where(inside,1.,-1.),origin,h)
  mesh=bpy.data.meshes.new(tag);mesh.from_pydata(vv.tolist(),[],ff.tolist());mesh.update();ob=bpy.data.objects.new(tag,mesh);bpy.context.collection.objects.link(ob);objects[tag]=ob
  np.savez(P/f'marching-grid-{tag}_v03.npz',vertices=vv,faces=ff)
  report['variants'][tag]={'cell_m':h,'mode':mode,'grid_samples':field.shape,'sample_count':int(field.size),'unique_vertices':len(vv),'triangles':len(ff),'odd_ray_lines':odd,'degenerate_triangles_skipped_as_engine':dropped,'seconds_including_field':time.time()-start}
  print(tag,report['variants'][tag],flush=True)
np.savez(P/'marching-grid-raw_v03.npz',vertices=v,faces=f)
(P/'marching-grid-report_v03.json').write_text(json.dumps(report,indent=2))
# Matching diagnostic gray, no geometry hidden by smooth normals or textures.
scene=bpy.context.scene;scene.render.engine='BLENDER_WORKBENCH';sh=scene.display.shading;sh.light='STUDIO';sh.color_type='SINGLE';sh.single_color=(.63,.66,.64);sh.show_shadows=True;sh.show_cavity=False;sh.show_object_outline=False;sh.background_type='WORLD'
scene.world.color=(.22,.22,.22);scene.view_settings.view_transform='Standard';scene.render.resolution_percentage=100
camdata=bpy.data.cameras.new('Comparison');camdata.type='ORTHO';cam=bpy.data.objects.new('Comparison',camdata);scene.collection.objects.link(cam);scene.camera=cam
views=[('front',(0,-1,0),(0,0,0),2.4),('three-quarter',(.65,-1,.1),(0,0,0),2.4),('side',(1,0,0),(0,0,0),2.7),('face',(0,-1,0),(0,-.15,.67),.65),('torso',(.35,-1,.05),(0,0,.15),1.05),('leg',(0,-1,0),(-.2,0,-.55),.7)]
for ob in objects.values():
 ob.hide_render=True
 for poly in ob.data.polygons:poly.use_smooth=False
for tag,ob in objects.items():
 ob.hide_render=False
 for name,direction,center,scale in views:
  scene.render.resolution_x=700;scene.render.resolution_y=875 if scale>1.2 else 700
  camdata.ortho_scale=scale;cam.location=Vector(center)+Vector(direction)*5;cam.rotation_euler=(Vector(center)-cam.location).to_track_quat('-Z','Y').to_euler();scene.render.filepath=str(P/f'marching-grid-{tag}_{name}_v03.png');bpy.ops.render.render(write_still=True)
 if tag!='raw':
  for other in scene.objects:other.select_set(False)
  ob.select_set(True);bpy.context.view_layer.objects.active=ob
  bpy.ops.export_scene.gltf(filepath=str(P/f'lizardfolk-marching-grid-{tag}_v03.glb'),export_format='GLB',use_selection=True,use_active_scene=True,export_texcoords=False,export_normals=True,export_materials='NONE',export_animations=False,export_cameras=False,export_lights=False)
 ob.hide_render=True;ob.hide_set(True)
objects['045mm_sdf'].hide_render=False;objects['045mm_sdf'].hide_set(False)
# Frame the selected result for interactive inspection; keep raw hidden for comparison.
ob=objects['045mm_sdf']
for item in scene.objects:item.select_set(False)
ob.select_set(True);bpy.context.view_layer.objects.active=ob
cam.hide_set(True)
for screen in bpy.data.screens:
 for area in screen.areas:
  if area.type=='VIEW_3D':
   space=area.spaces.active;space.shading.type='SOLID';space.shading.light='STUDIO';space.shading.color_type='SINGLE';space.shading.single_color=(.63,.66,.64)
   space.region_3d.view_location=(0,-.25,0);space.region_3d.view_distance=3.2
   space.region_3d.view_rotation=Vector((-.65,1,-.1)).to_track_quat('-Z','Y');space.region_3d.view_perspective='ORTHO'
bpy.ops.wm.save_as_mainfile(filepath=str(P/'lizardfolk-marching-grid_v03.blend'))
