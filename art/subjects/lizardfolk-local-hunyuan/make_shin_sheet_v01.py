from PIL import Image,ImageDraw,ImageFont
from pathlib import Path
OUT=Path(__file__).resolve().parent
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',25);small=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',18)
canvas=Image.new('RGB',(1500,1190),'#363a3b');d=ImageDraw.Draw(canvas)
for col,(tag,label) in enumerate([('raw','RAW'),('dissolve','10 DEGREE DISSOLVE ONLY'),('corrected','FIT PLANES + RIDGE + DISSOLVE')]):
 d.text((col*500+10,12),label,font=font,fill='white')
 for row,view in enumerate(['front','oblique']):
  im=Image.open(OUT/f'shin-ridge-{tag}_{view}_v01.png').convert('RGB');im.thumbnail((500,550));y=50+row*550
  canvas.paste(im,(col*500+(500-im.width)//2,y));d.text((col*500+10,y+520),view,font=small,fill='white')
d.text((10,1160),'One shin only; identical cameras, scale, flat shading and lighting. Knee/ankle transitions blended.',font=small,fill='white')
canvas.save(OUT/'lizardfolk-shin-ridge_comparison_v01.png')
