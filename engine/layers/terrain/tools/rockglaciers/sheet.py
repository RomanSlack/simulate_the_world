import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from rgl import *
ids=[8689,8693,8716,8718,8735,8737,8743,8641,8621,8628,8670,8595];S=500
im=Image.new('L',(4*S,3*S))
for k,i in enumerate(ids):
    o=O[i];p=Image.fromarray(shade(win(o['E'],o['N'],S)));d=ImageDraw.Draw(p)
    d.line([(x-o['E']+S/2,S/2-(y-o['N'])) for x,y in o['poly']+o['poly'][:1]],fill=255)
    d.text((5,5),'%d cls %d el %d'%(i,o['cls'],o['el']),fill=255);im.paste(p,(k%4*S,k//4*S))
im.save('/root/l6/form-rockglaciers/out/sheet.jpg',quality=80)
