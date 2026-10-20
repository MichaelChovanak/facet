"""Read-only export checks mirroring assets/models/README.md; numpy required."""
import json,struct,itertools
from pathlib import Path
import numpy as np
OUT=Path(__file__).resolve().parent
data=(OUT/'lizardfolk-female_v01.glb').read_bytes()
assert data[:4]==b'glTF'
length=struct.unpack_from('<I',data,12)[0];g=json.loads(data[20:20+length])
names=[n.get('name') for n in g['nodes']]
assert all(names) and len(names)==len(set(names))
required=['pelvis','torso','head']+[f'{part}.{side}' for side in ['L','R'] for part in ['upper_arm','forearm','hand','thigh','shin','foot']]
assert all(n in names for n in required)
assert len(g['scenes'])==1
assert not any(g.get(n) for n in ['images','textures','animations','cameras'])
assert all('skin' not in n for n in g['nodes']) # Blender can emit an unused skeleton skin table.
def matrix(n):
    if 'matrix' in n:return np.array(n['matrix']).reshape((4,4),order='F')
    x,y,z,w=n.get('rotation',[0,0,0,1]);m=np.eye(4)
    m[:3,:3]=np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]])@np.diag(n.get('scale',[1,1,1]))
    m[:3,3]=n.get('translation',[0,0,0]);return m
lo=np.full(3,np.inf);hi=-lo;tris=0;parents={}
stack=[(i,np.eye(4)) for i in g['scenes'][0]['nodes']]
while stack:
    i,parent=stack.pop();n=g['nodes'][i];world=parent@matrix(n)
    for child in n.get('children',[]):parents[child]=i;stack.append((child,world))
    if 'mesh' not in n:continue
    for p in g['meshes'][n['mesh']]['primitives']:
        assert p.get('mode',4)==4
        assert not any(k.startswith(('TEXCOORD','WEIGHTS','JOINTS')) for k in p['attributes'])
        a=g['accessors'][p['attributes']['POSITION']]
        tris+=g['accessors'][p['indices']]['count']//3
        for pt in itertools.product(*zip(a['min'],a['max'])):
            v=(world@np.array([*pt,1]))[:3];lo=np.minimum(lo,v);hi=np.maximum(hi,v)
for i,n in enumerate(g['nodes']):
    if n['name'].endswith('-mesh'):assert g['nodes'][parents[i]]['name']==n['name'][:-5]
assert tris<=20000 and abs(lo[1])<.03
assert abs((lo+hi)[0]/2)<.25 and abs((lo+hi)[2]/2)<.4
assert all(m['pbrMetallicRoughness'].get('roughnessFactor',1)==1 and m['pbrMetallicRoughness'].get('metallicFactor',1)==0 for m in g['materials'])
report={'status':'PASS','triangles':tris,'materials':len(g['materials']),'nodes':len(names),'bounds_gltf_m':[lo.tolist(),hi.tolist()],'size_gltf_m':(hi-lo).tolist(),'rigid_bone_parenting':True,'textures':0,'animations':0,'note':'Python checks against written contract; engine cargo tests not run; not promoted to assets/models.'}
(OUT/'export-check_v01.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
