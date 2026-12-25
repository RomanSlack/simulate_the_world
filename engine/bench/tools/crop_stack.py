import sys
from PIL import Image, ImageDraw
# cmp.py OUT x,y,w,h scale  label=path ...   stacks the same crop
out,box,sc=sys.argv[1],[int(v) for v in sys.argv[2].split(',')],float(sys.argv[3])
ims=[]
for a in sys.argv[4:]:
    l,p=a.split('=',1); i=Image.open(p).convert('RGB').crop((box[0],box[1],box[0]+box[2],box[1]+box[3]))
    i=i.resize((int(i.width*sc),int(i.height*sc)),Image.LANCZOS); ImageDraw.Draw(i).text((6,6),l,fill=(255,255,0)); ims.append(i)
o=Image.new('RGB',(ims[0].width,sum(i.height+4 for i in ims))); y=0
for i in ims: o.paste(i,(0,y)); y+=i.height+4
o.save(out,quality=90)
