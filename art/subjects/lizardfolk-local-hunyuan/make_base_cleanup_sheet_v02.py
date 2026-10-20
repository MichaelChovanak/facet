from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
OUT=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',23)
small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',18)
def sheet(views,name,w,h):
    canvas=Image.new('RGB',(w*len(views),3*(h+40)+45),'#363a3b');d=ImageDraw.Draw(canvas)
    rows=[('RAW: 39,928 TRIANGLES','before','v02'),('2 DEGREE: 33,352 TRIANGLES (-16.5%)','after','v01'),('5 DEGREE: 23,212 TRIANGLES (-41.9%)','after','v02')]
    for row,(label,tag,ver) in enumerate(rows):
        y=row*(h+40)+35;d.text((10,y-30),label,font=font,fill='white')
        for col,view in enumerate(views):
            im=Image.open(OUT/f'lizardfolk-base-cleanup-{tag}_{view}_{ver}.png').convert('RGB');im.thumbnail((w,h))
            canvas.paste(im,(col*w+(w-im.width)//2,y))
            d.text((col*w+10,y+h-24),view,font=small,fill='white')
    d.text((10,3*(h+40)+10),'Identical cameras, scale and flat shading. Each dissolve starts from the original raw mesh.',font=small,fill='white')
    canvas.save(OUT/name)
sheet(['front','side','back','three-quarter'],'lizardfolk-base-cleanup_review_v02.png',360,450)
sheet(['face','torso','leg'],'lizardfolk-base-cleanup_detail_v02.png',480,480)
