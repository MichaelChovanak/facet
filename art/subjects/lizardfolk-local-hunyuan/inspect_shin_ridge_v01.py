import bpy,json,numpy as np
from pathlib import Path
OUT=Path(__file__).resolve().parent
with bpy.data.libraries.load(str(OUT/'lizardfolk-shin-ridge_v01.blend')) as (src,dst): dst.scenes=src.scenes
scene=dst.scenes[0]
r={}
P,Q=[p['y_equals_ax_plus_bz_plus_c'] for p in json.loads((OUT/'shin-planes_v01.json').read_text())['planes']]
for tag,name in [('raw','RAW_shin'),('dissolve','SHIN_dissolve'),('corrected','SHIN_corrected')]:
 ob=next(o for o in scene.objects if o.name==name);me=ob.data;me.calc_loop_triangles()
 v=np.array([p.co[:] for p in me.vertices]);f=np.array([t.vertices[:] for t in me.loop_triangles]);np.savez(OUT/f'shin-{tag}-geometry_v01.npz',vertices=v,faces=f)
 c=v[f].mean(1);local=(c[:,0]>-.27)&(c[:,0]<-.115)&(c[:,2]>-.725)&(c[:,2]<-.495)&(c[:,1]<-.5)
 core=(c[:,0]>-.235)&(c[:,0]<-.155)&(c[:,2]>-.67)&(c[:,2]<-.555)&(c[:,1]<-.65)
 target=np.maximum(P[0]*c[:,0]+P[1]*c[:,2]+P[2],Q[0]*c[:,0]+Q[1]*c[:,2]+Q[2]);err=abs(c[:,1]-target)
 r[tag]=dict(local_box_triangles=int(local.sum()),core_triangles=int(core.sum()),core_mean_distance_y_to_fitted_envelope=float(err[core].mean()),core_max_distance_y_to_fitted_envelope=float(err[core].max()))
(OUT/'shin-core-validation_v01.json').write_text(json.dumps(r,indent=2));print(json.dumps(r,indent=2))
