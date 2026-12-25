import sys; sys.path.insert(0,'/root/l6/check-looks/tool')
import look, numpy as np
sys.modules['__main__'].Place=look.Place
idx=look.index(); z=np.load(look.W+'/cache/windows.npz'); rng=np.random.default_rng(5)
pos=z['pos'][z['dx']==1.0]; out=[]
for k in rng.permutation(len(pos)):
    e,n=pos[k]
    r=next((r for r in idx if np.isfinite(look.crop(r,e,n,150)).all()),None)
    if r is None or r[2]!=1.0: continue
    p=look.block(e,n,'quartzite'); lid=look.crop(r,e,n,150)
    g=np.arange(300)-149.5; E,N=np.meshgrid(g,-g); E=E+e-p.e; N=N+n-p.n
    h=p.h18.copy(); s=np.median(p.f[0]**2+p.f[1]**2)
    a=p.coarse(E,N)
    # exact form of the correction on cell means: each axis h - (h[+1]-2h+h[-1])/24
    d=np.zeros_like(h)
    d[1:-1,1:-1]=(h[1:-1,2:]+h[1:-1,:-2]+h[2:,1:-1]+h[:-2,1:-1]-4*h[1:-1,1:-1])/24
    p.h18=h-d; b=p.coarse(E,N)
    sl=np.degrees(np.arctan(np.hypot(*np.gradient(a)))).mean()
    rm=lambda q:np.sqrt(np.mean((lid-q)**2))
    q=lambda x:np.quantile(np.hypot(*np.gradient(np.hypot(*np.gradient(x)))),.99)
    out.append((sl,rm(a),rm(b),q(lid),q(a),q(b)))
    if len(out)>=40: break
o=np.array(out)
for lo,hi in ((0,15),(15,30),(30,90)):
    m=o[(o[:,0]>=lo)&(o[:,0]<hi)]
    if len(m): print(lo,hi,len(m),'rms to lidar before/after %.3f %.3f'%tuple(np.median(m[:,1:3],0)),'better in',int((m[:,2]<m[:,1]).sum()),'bend p99 lidar/before/after %.3f %.4f %.4f'%tuple(np.median(m[:,3:],0)))
