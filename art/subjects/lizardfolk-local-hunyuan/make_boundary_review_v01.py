from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import trimesh,numpy as np,json
P=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',24);small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',20)
def sheet(views,name,w,h):
 out=Image.new('RGB',(w*2,len(views)*(h+35)+55),'#343839');d=ImageDraw.Draw(out)
 for col,(tag,label) in enumerate([('before','Before - 11,844 triangles'),('after','Rebuilt - 11,224 triangles')]):
  d.text((col*w+15,12),label,font=font,fill='white')
  for row,view in enumerate(views):
   im=Image.open(P/f'boundary-rebuild-{tag}_{view}_v01.png').convert('RGB');im.thumbnail((w,h));y=55+row*(h+35)
   out.paste(im,(col*w+(w-im.width)//2,y));d.text((col*w+15,y+h+4),view,font=small,fill='white')
 out.save(P/name)
sheet(['neck','abs','knees'],'lizardfolk-boundary-rebuild_details_v01.png',520,520)
sheet(['three-quarter','front','side'],'lizardfolk-boundary-rebuild_comparison_v01.png',400,500)
p=P/'lizardfolk-boundary-rebuild_v01.glb'
scene=trimesh.load(p,force='scene',process=False);m=trimesh.load(p,force='mesh',process=False);m.merge_vertices()
qa={'geometry_count':len(scene.geometry),'triangles':len(m.faces),'watertight':m.is_watertight,'consistent_winding':m.is_winding_consistent,'degenerate_faces':int((m.area_faces<1e-12).sum()),'connected_components':len(m.split(only_watertight=False)),'finite_vertices':bool(np.isfinite(m.vertices).all())}
(P/'boundary-rebuild-export-qa_v01.json').write_text(json.dumps(qa,indent=2));print(json.dumps(qa,indent=2))
