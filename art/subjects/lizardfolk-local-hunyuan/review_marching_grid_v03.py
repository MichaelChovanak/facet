from pathlib import Path
import numpy as np,trimesh,json
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from PIL import Image,ImageDraw,ImageFont
p=Path('subjects/lizardfolk-local-hunyuan');d=np.load(p/'marching-grid-045mm_sdf_v03.npz');m=trimesh.Trimesh(d['vertices'],d['faces'],process=False);_,ct=np.unique(np.sort(m.edges,axis=1),axis=0,return_counts=True);adj=m.face_adjacency;g=coo_matrix((np.ones(len(adj)),(adj[:,0],adj[:,1])),shape=(len(m.faces),len(m.faces)));nc,labels=connected_components(g,directed=False)
r={'vertices':len(m.vertices),'triangles':len(m.faces),'boundary_edges':int((ct==1).sum()),'nonmanifold_edges':int((ct>2).sum()),'watertight':m.is_watertight,'consistent_winding':m.is_winding_consistent,'component_triangles':sorted(np.bincount(labels).tolist(),reverse=True)};(p/'marching-grid-qa_v03.json').write_text(json.dumps(r,indent=2));print(r)
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',24)
out=Image.new('RGB',(1000,1640),'#343839');draw=ImageDraw.Draw(out)
for col,(tag,ver,label) in enumerate([('040mm_sdf','v02','4 cm / 5,902 triangles'),('045mm_sdf','v03',f'4.5 cm / {len(m.faces):,} triangles')]):
 draw.text((col*500+12,12),label,font=font,fill='white')
 for row,view in enumerate(['three-quarter','face','leg']):
  im=Image.open(p/f'marching-grid-{tag}_{view}_{ver}.png').convert('RGB');im.thumbnail((500,510));out.paste(im,(col*500+(500-im.width)//2,55+row*525))
out.save(p/'lizardfolk-marching-grid_comparison_v03.png')
