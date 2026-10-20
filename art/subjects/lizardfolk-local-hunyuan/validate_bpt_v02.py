import json
from pathlib import Path
import numpy as np
import trimesh
OUT=Path(__file__).resolve().parent
report={}
for name in ['lizardfolk-female_geometry_21_v04.glb','lizardfolk-128-bpt_v01.glb','lizardfolk-128-bpt_v02.glb']:
    m=trimesh.load(OUT/name,force='mesh',process=False)
    incidence=np.bincount(m.edges_unique_inverse)
    report[name]=dict(vertices=len(m.vertices),triangles=len(m.faces),watertight=bool(m.is_watertight),boundary_edges=int((incidence==1).sum()),edges_more_than_two_faces=int((incidence>2).sum()),components=len(m.split(only_watertight=False)),bounds=m.bounds.tolist())
(OUT/'bpt-validation_v02.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))
