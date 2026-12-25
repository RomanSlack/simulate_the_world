import json,sys,numpy as np
from PIL import Image
P='/data/stw/refs/pairs/'
V=json.load(open('/data/stw/swarm/hour-1600/engine/bench/mountains/views.json'))
def lin(a):
    a=a.astype(np.float32)/255; return np.where(a<=.04045,a/12.92,((a+.055)/1.055)**2.4).astype(np.float32)
def box(a,s):
    H,W=a.shape[0]//s*s,a.shape[1]//s*s; return a[:H,:W].reshape(H//s,s,W//s,s,-1).mean((1,3)).squeeze()
for v in V:
    s=4; o={}
    ph=np.asarray(Image.open(P+v+'/photo.jpg').convert('RGB')); H,W=ph.shape[:2]
    def ld(p): return np.asarray(Image.open(p).convert('RGB').resize((W,H)) )
    o['photo']=box(lin(ph),s); o['eng']=box(lin(ld(f'/data/stw/swarm/before-S6/{v}.jpg')),s)
    for k in('no_albedo','sun_vis','sky_vis'): o[k]=box(lin(ld(P+f'{v}/aux/{k}.png')),s)
    o['eng12']=box(lin(ld(P+f'{v}/beauty.png')),s)
    d=np.load(P+v+'/depth_m.npy',mmap_mode='r'); o['d']=np.array(d[2::4,2::4])[:H//s,:W//s]
    for k in('region','sky','wires'): o[k]=box((np.asarray(Image.open(P+f'{v}/{k}.png'))>0).astype(np.float32),s)
    np.savez_compressed(f'pk_{v}.npz',**{k:x.astype(np.float16 if k!='d' else np.float32) for k,x in o.items()}); print(v,flush=True)
    del o
