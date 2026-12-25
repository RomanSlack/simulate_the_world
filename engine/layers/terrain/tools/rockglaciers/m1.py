import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from meas import *
S=360;ids=[8716,8735,8737,8743];im=Image.new('L',(4*S*1,2*S))
im=Image.new('L',(4*540,2*540))
for k,i in enumerate(ids):
    o=O[i];H=win(o['E'],o['N'],384);H=np.where(np.isfinite(H),H,np.nanmean(H))
    for r,z in enumerate((shade(H),shade((H-coarse(H))*1.,1.))): im.paste(Image.fromarray(z).resize((536,536)),(k*540,r*540))
im.save('/root/l6/form-rockglaciers/out/zoom.jpg',quality=80)
for i in [8716,8735,8718,8737,8743,8738,8742]:
    o=O[i];xs=[p[0] for p in o['poly']];ys=[p[1] for p in o['poly']]
    print(i,'cls',o['cls'])
    for N in np.arange(max(ys)-32,min(ys),-64):
        for E in np.arange(min(xs)+32,max(xs),64):
            if inside(o['poly'],E,N): show('  ',E,N,stat(E,N))
