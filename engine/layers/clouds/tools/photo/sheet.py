import sys
from PIL import Image,ImageDraw
out,d=sys.argv[1],sys.argv[2]; ns=sys.argv[3:]
rows=[]
for n in ns:
    r=[]
    for k in('old','new'):
        try:a=Image.open(f'{d}/{k}/{n}.jpg').convert('RGB')
        except OSError: continue
        a=a.crop((0,0,a.width,int(a.height*.62))) if n in('owner','lowsun') else a
        a=a.resize((960,int(a.height*960/a.width)));ImageDraw.Draw(a).text((8,8),n+' '+k,fill=(255,0,0));r.append(a)
    rows.append(r)
im=Image.new('RGB',(1924,sum(max(a.height for a in r)+4 for r in rows)))
y=0
for r in rows:
    for i,a in enumerate(r): im.paste(a,(i*964,y))
    y+=max(a.height for a in r)+4
im.save(out,quality=88)
