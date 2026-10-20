from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import trimesh,json,numpy as np
p=Path('subjects/lizardfolk-local-hunyuan')
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',22)
small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',18)
variants=[('Raw / 39,928 tris','body-ridge-before_{}_v02.png'),('Dissolve 10 / 14,028 tris','lizardfolk-base-cleanup-after_{}_v03.png'),('Ridge + 10 / 15,608 tris','body-ridge-after_{}_v02.png'),('Ridge + 15 / 11,844 tris','body-ridge-after_{}_v03.png')]
def sheet(views,name,w,h):
    out=Image.new('RGB',(w*4,(h+35)*len(views)+75),'#343839');d=ImageDraw.Draw(out)
    for col,(label,pattern) in enumerate(variants):
        d.text((col*w+10,12),label,font=font,fill='white')
        for row,view in enumerate(views):
            im=Image.open(p/pattern.format(view)).convert('RGB');im.thumbnail((w,h))
            y=50+row*(h+35);out.paste(im,(col*w+(w-im.width)//2,y))
            d.text((col*w+10,y+h+4),view,font=small,fill='white')
    out.save(p/name)
sheet(['three-quarter','front'],'lizardfolk-body-ridge_comparison_v03.png',400,500)
sheet(['face','torso','leg'],'lizardfolk-body-ridge_details_v03.png',400,440)
qa={}
for ver in ['v02','v03']:
    scene=trimesh.load(p/f'lizardfolk-body-ridge_{ver}.glb',force='scene',process=False)
    m=trimesh.load(p/f'lizardfolk-body-ridge_{ver}.glb',force='mesh',process=False)
    # GLB splits vertices at hard normals; weld coincident vertices for topology audit only.
    welded=m.copy();welded.merge_vertices()
    qa[ver]={'exported_geometry_count':len(scene.geometry),'triangles':len(m.faces),'finite_vertices':bool(np.isfinite(m.vertices).all()),'degenerate_faces':int((m.area_faces<1e-12).sum()),'watertight_after_normal_split_weld':bool(welded.is_watertight),'consistent_winding':bool(welded.is_winding_consistent),'connected_components':len(welded.split(only_watertight=False))}
(p/'body-ridge-export-qa_v03.json').write_text(json.dumps(qa,indent=2));print(json.dumps(qa,indent=2))
