from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
OUT=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',24)
small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',19)
def paste_fit(canvas,path,box):
    im=Image.open(path).convert('RGBA');im.thumbnail((box[2],box[3]))
    canvas.paste(im,(box[0]+(box[2]-im.width)//2,box[1]+(box[3]-im.height)//2),im)
canvas=Image.new('RGB',(1800,670),'#b8b8b8');d=ImageDraw.Draw(canvas)
labels=['REFERENCE','RAW: FRONT','RAW: SIDE','RAW: BACK','RAW: THREE-QUARTER']
paths=[OUT.parent/'lizardfolk-female/lizardfolk-female_cutout_v02.png']+[OUT/f'lizardfolk-base-after_{view}_v07.png' for view in ['front','side','back','three-quarter']]
for i,(label,path) in enumerate(zip(labels,paths)):
    paste_fit(canvas,path,(i*360,50,360,570));d.text((i*360+12,12),label,font=font,fill='black')
d.text((12,638),'Hunyuan 2.1 | 128 extraction | 50 steps | seed 42 | Raw geometry, flat-shaded gray display, no cleanup',font=small,fill='black')
canvas.save(OUT/'lizardfolk-base_review_v07.png')
canvas=Image.new('RGB',(1500,620),'#b8b8b8');d=ImageDraw.Draw(canvas)
for i,view in enumerate(['face','torso','leg']):
    paste_fit(canvas,OUT/f'lizardfolk-base-after_{view}_v07.png',(i*500,45,500,530));d.text((i*500+12,12),view.upper(),font=font,fill='black')
d.text((12,590),'Raw mesh detail: inspect broad surfaces and transitions, not just the individual extraction triangles.',font=small,fill='black')
canvas.save(OUT/'lizardfolk-base_detail_v07.png')
