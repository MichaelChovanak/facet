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
        label='128 RAW / BEFORE' if tag=='before' else '128 / 5 DEGREE DISSOLVE'
        d.text((12,y-27),label,font=font,fill='white')
        for col,view in enumerate(views):
            im=Image.open(OUT/f'lizardfolk-cleanup128-{tag}_{view}_v02.png').convert('RGB')
            im.thumbnail((width,height))
            result.paste(im,(col*width+(width-im.width)//2,y))
            d.text((col*width+12,y+height-24),view,font=small,fill='white')
    d.text((12,2*height+115),'Same cameras and gray display. Angle-based dissolve only; no smoothing or scale fitting.',font=small,fill='white')
    result.save(OUT/name)
sheet(['front','side','back','three-quarter'],'lizardfolk-128-cleanup_review_v02.png',360,450)
sheet(['face','hands'],'lizardfolk-128-cleanup_detail_v02.png',550,550)
