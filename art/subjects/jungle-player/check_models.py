"""Audit the exported glTF files directly. Run with Blender in background."""
import struct
import json
import sys
from pathlib import Path
import bpy
import bmesh
from mathutils import Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

art = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(art/'tools'))
import facet_blender as fb

def check(file):
    raw = file.read_bytes()
    magic,version,length,n,kind=struct.unpack_from('<4sIIII',raw)
    assert (magic,version,length,kind)==(b'glTF',2,len(raw),0x4e4f534a)
    doc=json.loads(raw[20:20+n])
    assert len(doc['scenes'])==1 and doc['scene']==0 and doc['scenes'][0]['name']==file.stem
    assert all(not doc.get(k) for k in ('animations','images','textures','cameras'))
    nodes=doc['nodes']
    # Blender also emits the rig as unused skin metadata on rigid exports.
    assert all('skin' not in node for node in nodes)
    names=[node['name'] for node in nodes]
    assert all(names) and len(set(names))==len(names)
    parents={names[j]:node['name'] for node in nodes for j in node.get('children',[])}
    bones={b[0] for b in fb.HUMANOID}
    for b,_,_,parent in fb.HUMANOID:
        assert b in names and (not parent or parents[b]==parent),b
    for mat in doc['materials']:
        pbr=mat['pbrMetallicRoughness']
        assert pbr['metallicFactor']==0 and pbr.get('roughnessFactor',1)==1
    assert len(doc['materials'])==6
    triangles=0
    corners=[]
    def walk(i,base):
        nonlocal triangles
        node=nodes[i]
        x,y,z,w=node.get('rotation',(0,0,0,1))
        m=base@Matrix.LocRotScale(Vector(node.get('translation',(0,0,0))),Quaternion((w,x,y,z)),Vector(node.get('scale',(1,1,1))))
        if 'mesh' in node:
            assert parents[names[i]] in bones and names[i].startswith(parents[names[i]]+'-')
            for p in doc['meshes'][node['mesh']]['primitives']:
                assert p.get('mode',4)==4 and set(p['attributes'])=={'NORMAL','POSITION'}
                a=doc['accessors'][p['attributes']['POSITION']]
                triangles+=doc['accessors'][p['indices']]['count']//3
                for k in range(8):
                    corners.append(m@Vector([a['max' if k>>j&1 else 'min'][j] for j in range(3)]))
        for j in node.get('children',[]): walk(j,m)
    for root in doc['scenes'][0]['nodes']: walk(root,Matrix.Identity(4))
    lo,hi = [Vector(list(map(fn,zip(*corners)))) for fn in [min,max]]
    assert abs(lo.y)<.03 and abs((lo.x+hi.x)/2)<.25 and abs((lo.z+hi.z)/2)<.4
    assert 0<triangles<=20000 and 1.8<hi.y<2.2
    fb.reset()
    bpy.ops.import_scene.gltf(filepath=str(file),disable_bone_shape=True)
    bpy.context.view_layer.update()
    solids=[]
    for obj in bpy.context.scene.objects:
        if obj.type!='MESH': continue
        bm=bmesh.new()
        bm.from_mesh(obj.data)
        bm.transform(obj.matrix_world)
        bmesh.ops.remove_doubles(bm,verts=list(bm.verts),dist=.000001)
        bm.normal_update()
        assert all(e.is_manifold and e.is_contiguous for e in bm.edges),obj.name
        assert all(face.calc_area()>1e-10 for face in bm.faces),obj.name
        # Test the disconnected closed pieces separately, including small details.
        remaining=set(bm.faces)
        while remaining:
            group=[remaining.pop()]
            for face in group:
                for edge in face.edges:
                    for other in edge.link_faces:
                        if other in remaining:
                            remaining.remove(other)
                            group.append(other)
            xyz=[v.co.copy() for face in group for v in face.verts]
            p=xyz[0]
            assert sum((a-p).dot((b-p).cross(c-p)) for a,b,c in zip(xyz[::3],xyz[1::3],xyz[2::3]))>0, obj.name
            tree=BVHTree.FromPolygons(xyz,[(i,i+1,i+2) for i in range(0,len(xyz),3)],all_triangles=True)
            solids.append((obj.name,tree))
        bm.free()
    assert triangles==fb.triangles(), (triangles,fb.triangles(),len(solids))
    links=[set() for s in solids]
    for i,(_,tree) in enumerate(solids):
        for j in range(i):
            if tree.overlap(solids[j][1]):
                links[i].add(j)
                links[j].add(i)
    remaining=set(range(len(solids)))
    groups=[]
    while remaining:
        group=[remaining.pop()]
        for i in group:
            for j in links[i]&remaining:
                remaining.remove(j)
                group.append(j)
        groups.append([solids[i][0] for i in group])
    groups.sort(key=len,reverse=True)
    print('AUDIT',file.name,triangles,'triangles,',len(bones),'joints,',len(doc['meshes']),'meshes,',len(solids),'solids,',len(groups),'contact groups',groups[1:], 'bounds',lo,hi)
    assert len(groups)==1, groups[1:]

for name in ['coral-runner','canopy-gatherer']:
    folder = art/'.tools'/'jungle-player'/'studies'/name if '--draft' in fb.main_args() else art/'subjects'/name/'model'
    check(folder/(name+'.glb'))
