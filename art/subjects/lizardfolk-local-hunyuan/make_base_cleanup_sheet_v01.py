"""Assemble unmodified matching-camera Blender renders into labeled sheets."""
from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
OUT=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',22)
small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',18)
def sheet(views,name,width,height):
    result=Image.new('RGB',(len(views)*width,2*height+145),'#363a3b')
    d=ImageDraw.Draw(result)
    for row,tag in enumerate(['before','after']):
        y=45+row*(height+30)
        label='BEFORE: 39,928 TRIANGLES' if tag=='before' else 'AFTER: 33,352 TRIANGLES (-16.5%)'
        d.text((12,y-27),label,font=font,fill='white')
        for col,view in enumerate(views):
            im=Image.open(OUT/f'lizardfolk-base-cleanup-{tag}_{view}_v01.png').convert('RGB')
            im.thumbnail((width,height))
            result.paste(im,(col*width+(width-im.width)//2,y))
            d.text((col*width+12,y+height-24),view,font=small,fill='white')
    d.text((12,2*height+115),'Same cameras, flat shading and scale. 2 degree dissolve; sampled surface change below 0.8 mm.',font=small,fill='white')
    result.save(OUT/name)
sheet(['front','side','back','three-quarter'],'lizardfolk-base-cleanup_review_v01.png',360,450)
sheet(['face','torso','leg'],'lizardfolk-base-cleanup_detail_v01.png',480,480)
