from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

root=Path(__file__).parent
reference=Image.open(root.parent/'lizardfolk-design-kit/lizardfolk-design-kit_detail-head_v01.png')
sheet=Image.new('RGB',(1600,1000),'#D8D8D8')
draw=ImageDraw.Draw(sheet)
font=ImageFont.truetype('C:/Windows/Fonts/arial.ttf',22)
draw.text((24,12),'MALE HEAD TRIAL  |  Reference above, face checkpoint below',fill='#303638',font=font)
boxes=[(20,45,409,446),(416,45,815,446),(818,45,1197,446),(1199,15,1535,446)]
for i,(view,box) in enumerate(zip(['front','profile','threequarter','top'],boxes)):
    crop=reference.crop(box)
    crop.save(root/f'reference-male-{view}.png')
    crop.thumbnail((380,400))
    sheet.paste(crop,(i*400+(400-crop.width)//2,50))
    model=Image.open(root/f'lizardfolk-head-trial_{view}_v01.png').convert('RGBA')
    # Camera renders all share one scale. Do not independently fit their silhouettes.
    model=model.resize((400,400))
    sheet.paste(model,(i*400,510),model)
    draw.text((i*400+24,465),view.upper(),fill='#303638',font=font)
draw.text((24,930),'Face study only: horns and crest deferred. Reference crops are illustrative, not calibrated overlays.',fill='#303638',font=font)
sheet.save(root/'lizardfolk-head-trial_comparison_v01.png')
