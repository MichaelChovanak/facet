from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import numpy as np,trimesh,json
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
P=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',21);small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',17)
items=[('raw','Raw: 39,928 tris'),('025mm_sdf','2.5 cm: 15,209 tris'),('035mm_sdf','3.5 cm: 7,670 tris'),('050mm_sdf','5 cm: 3,672 tris'),('070mm_sdf','7 cm: 1,786 tris')]
def sheet(items,views,name,w,h):
 im=Image.new('RGB',(len(items)*w,55+len(views)*(h+30)),'#343839');d=ImageDraw.Draw(im)
 for col,(tag,label) in enumerate(items):
  d.text((col*w+10,12),label,font=font,fill='white')
  for row,view in enumerate(views):
   pic=Image.open(P/f'marching-grid-{tag}_{view}_v01.png').convert('RGB');pic.thumbnail((w,h));y=55+row*(h+30);im.paste(pic,(col*w+(w-pic.width)//2,y));d.text((col*w+10,y+h+3),view,font=small,fill='white')
 im.save(P/name)
sheet(items,['three-quarter','front'],'lizardfolk-marching-grid_comparison_v01.png',350,438)
sheet(items,['face','torso','leg'],'lizardfolk-marching-grid_details_v01.png',350,350)
sheet([('050mm_sdf','5 cm: signed distance'),('050mm_binary','5 cm: binary inside/outside')],['three-quarter','face'],'lizardfolk-marching-grid_binary_v01.png',500,550)
qa={}
for file in sorted(P.glob('marching-grid-*_v01.npz')):
 data=np.load(file);m=trimesh.Trimesh(data['vertices'],data['faces'],process=False);edges=np.sort(m.edges,axis=1);_,ct=np.unique(edges,axis=0,return_counts=True)
 adj=m.face_adjacency;graph=coo_matrix((np.ones(len(adj)),(adj[:,0],adj[:,1])),shape=(len(m.faces),len(m.faces)))
 n,labels=connected_components(graph,directed=False)
 qa[file.stem]={'vertices':len(m.vertices),'triangles':len(m.faces),'boundary_edges':int((ct==1).sum()),'nonmanifold_edges':int((ct>2).sum()),'winding_consistent':m.is_winding_consistent,'watertight':m.is_watertight,'component_triangles':sorted(np.bincount(labels).tolist(),reverse=True),'unused_vertices':len(m.vertices)-len(np.unique(m.faces))}
(P/'marching-grid-qa_v01.json').write_text(json.dumps(qa,indent=2))
