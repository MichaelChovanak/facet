"""Assemble unmodified matching-camera Blender renders into labeled sheets."""
from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
OUT=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',22)
small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',18)
def sheet(views,name,width,height):
    result=Image.new('RGB',(len(views)*width,3*height+145),'#363a3b')
    d=ImageDraw.Draw(result)
    for row,tag in enumerate(['mini','full','21']):
        y=45+row*(height+30)
        label='MINI TURBO / 256 / 5 STEPS' if tag=='mini' else ('FULL 2.0 / 512 / 50 STEPS' if tag=='full' else 'HUNYUAN 2.1 / 512 / 50 STEPS')
        d.text((12,y-27),label,font=font,fill='white')
        for col,view in enumerate(views):
            im=Image.open(OUT/f'lizardfolk-raw-{tag}_{view}_v01.png').convert('RGB')
            im.thumbnail((width,height))
            result.paste(im,(col*width+(width-im.width)//2,y))
            d.text((col*width+12,y+height-24),view,font=small,fill='white')
    d.text((12,3*height+115),'Same reference, seed 42, cameras and gray display. Raw geometry; no cleanup or scale fitting.',font=small,fill='white')
    result.save(OUT/name)
sheet(['front','side','back','three-quarter'],'lizardfolk-raw-comparison-21_review_v01.png',360,450)
sheet(['face','hands'],'lizardfolk-raw-comparison-21_detail_v01.png',550,550)
