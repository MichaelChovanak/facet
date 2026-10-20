import json
from pathlib import Path
import numpy as np,trimesh
from scipy.optimize import least_squares
OUT=Path(__file__).resolve().parent
raw=trimesh.load(OUT/'lizardfolk-female_geometry_21_v07.glb',force='mesh',process=False)
v=raw.vertices[:,[0,2,1]].copy();v[:,1]*=-1
m=trimesh.Trimesh(v,raw.faces,process=False);c=m.triangles_center;n=m.face_normals;a=m.area_faces
mask=(c[:,0]<-.12)&(c[:,1]<-.5)&(c[:,2]>-.69)&(c[:,2]<-.53)
angle=np.degrees(np.arctan2(n[:,1],n[:,0]));planes=[]
for low,high in [(-155,-105),(-85,-35)]:
 sel=mask&(angle>low)&(angle<high)&(abs(n[:,2])<.65)
 pts=c[sel];w=a[sel];w=w/w.mean()
 A=np.column_stack([pts[:,0],pts[:,2],np.ones(len(pts))]);b=pts[:,1]
 initial=np.linalg.lstsq(A*np.sqrt(w[:,None]),b*np.sqrt(w),rcond=None)[0]
 r=least_squares(lambda coef:(A@coef-b)*np.sqrt(w),initial,loss='soft_l1',f_scale=.0015)
 planes.append(dict(y_equals_ax_plus_bz_plus_c=r.x.tolist(),fit_triangles=int(sel.sum()),rms_y_residual=float(np.sqrt(np.mean((A@r.x-b)**2))),azimuth_degrees=[low,high]))
(OUT/'shin-planes_v01.json').write_text(json.dumps(dict(planes=planes,frame='Blender: x, y, z; negative X shin; front negative Y',method='Area-weighted soft-L1 robust plane regression on manually constrained interior front patches'),indent=2))
