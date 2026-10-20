import bpy,json
from pathlib import Path
from mathutils import Vector
from mathutils.bvhtree import BVHTree
OUT=Path(r'C:/Users/mchov/code/facet/art/subjects/lizardfolk-local-hunyuan')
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

meshes={}
for ver in ['v02','v03','v04']:
    old=set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(OUT/f'lizardfolk-base-cleanup_{ver}.glb'))
    meshes[ver]=max((o.data for o in bpy.data.objects if o not in old and o.type=='MESH'),key=lambda m:len(m.polygons))
base=meshes['v02'];base_tree=tree(base)
r={ver:{'five_to_candidate':deviation(base,tree(mesh)),'candidate_to_five':deviation(mesh,base_tree)} for ver,mesh in meshes.items() if ver!='v02'}
(OUT/'base-cleanup-vs5_v04.json').write_text(json.dumps(r,indent=2))
print(json.dumps(r,indent=2))
