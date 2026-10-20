import json,numpy as np,trimesh
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from pathlib import Path
OUT=Path(__file__).resolve().parent
P,Q=[p['y_equals_ax_plus_bz_plus_c'] for p in json.loads((OUT/'shin-planes_v01.json').read_text())['planes']]
fig,axes=plt.subplots(1,3,figsize=(13,4.8),layout='constrained')
for ax,z in zip(axes,[-.57,-.61,-.65]):
 for tag,color,label in [('raw','#777777','Raw'),('dissolve','#ca7921','Dissolve only'),('corrected','#158f83','Plane + ridge correction')]:
  d=np.load(OUT/f'shin-{tag}-geometry_v01.npz');m=trimesh.Trimesh(d['vertices'],d['faces'],process=False)
  seg=trimesh.intersections.mesh_plane(m,[0,0,1],[0,0,z])
  sel=(seg[:,:,0].min(1)>-.28)&(seg[:,:,0].max(1)<-.11)&(seg[:,:,1].max(1)<-.64)
  for i,s in enumerate(seg[sel]):ax.plot(s[:,0]*1000,s[:,1]*1000,color=color,lw=2,label=label if i==0 else None)
 x=np.linspace(-.255,-.13,120);y=np.maximum(P[0]*x+P[1]*z+P[2],Q[0]*x+Q[1]*z+Q[2])
 ax.plot(x*1000,y*1000,'--',color='#4467b3',lw=1,label='Fitted planes')
 ax.set_title(f'Cross-section at z = {z:.2f} m');ax.set_xlabel('x (mm)');ax.set_ylabel('y (mm; front is downward)');ax.set_aspect('equal');ax.set_xlim(-260,-125);ax.set_ylim(-730,-640);ax.grid(alpha=.2)
axes[0].legend(fontsize=8,loc='upper left')
fig.suptitle('Same shin: measured geometry sections through the fitted ridge',fontsize=15)
fig.savefig(OUT/'lizardfolk-shin-ridge_sections_v01.png',dpi=150)
