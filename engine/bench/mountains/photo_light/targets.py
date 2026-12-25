import json,sys,math,numpy as np
sys.path[:0]=['/data/stw/swarm/hour-1600/engine/layers/atmosphere/tools/reference','/data/stw/swarm/hour-1600/engine/layers/lighting-gi/tools']
import vv014_path_lrt as vp
from datetime import datetime,timezone
from PIL import Image
V=json.load(open('/data/stw/swarm/hour-1600/engine/bench/mountains/views.json'))
E=[0.5,1,1.5,2,2.5,3,3.5,4,5,6,8,10,12,14,16,20,25,30]
out=[]
for v in V:
    p=V[v]['pose'];t=datetime.fromisoformat(V[v]['utc']).replace(tzinfo=timezone.utc); el,_,az=vp.noaa_sun(t,p['lat'],p['lon'])
    d=np.load(f'/data/stw/refs/pairs/{v}/depth_m.npy')/1000; H,W=d.shape
    f=(H/2)/math.tan(math.radians(p['fov_v_deg']/2)); rows=np.arange(H)
    M=np.asarray(Image.open(f'/data/stw/refs/pairs/{v}/region.png'))>0
    T=[]
    for a,b in zip(E[:-1],E[1:]):
        m=M&(d>=a)&(d<b)
        if m.sum()<2000: continue
        r,c=np.nonzero(m); e=p['pitch']+math.degrees(math.atan((H/2-np.median(r))/f)); ph=p['heading_true']+math.degrees(math.atan((np.median(c)-W/2)/f)); km=float(np.median(d[m]))
        h=km*math.tan(math.radians(e)); T.append(f'{a}-{b}:{ph-az:.2f}:{km:.3f}:{h*1000+km*km*1e6/2/6.371e6:.1f}')
    # sky band: a bit above the ridge, own entry
    out.append(f'$B out/h16/{v}.json --preset clean --aod {V[v]["aod550"]} --albedo 0.15 --sun-el {el:.2f} --targets {",".join(T)}')
A=249.1
W=[('olympus',124.3,9,1200),('twin',135.6,16.7,1300),('lone',155.7,21.2,1300),('traverse',187,28.7,250),('oquirrh',254.9,17.6,400),('kesler',247.5,29.3,900)]
out.append('$B out/h16/h1600.json --preset clean --albedo 0.2 --sun-el 53.60 --targets '+','.join(f'{n}:{a-A:.1f}:{k}:{h}' for n,a,k,h in W))
open(sys.argv[1],'w').write('set -e\nmkdir -p out/h16\n/root/l5/l5slot env CARGO_BUILD_JOBS=3 cargo build --release -p stw-atmosphere --bin valley-bench 2>&1 | tail -2\nB=${CARGO_TARGET_DIR:-target}/release/valley-bench\n'+'\n'.join(out)+'\n')
