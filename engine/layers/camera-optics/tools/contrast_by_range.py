#!/usr/bin/env python3
"""Do cameras add contrast to flat scenes? Midtone slope of 80 raw and JPEG pairs against the scene's
own range (camera-optics-0017). Runs beside camera_fit.py on the pod that holds the pairs."""
import os,sys,json,numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from camera_fit import SKIP,encode
from hdrplus_fit import YW,meter
rows=[]
for d in ('rpu_pairs','rpu_nikon_era'):
    D='/workspace/stw/derived/camera-optics/'+d
    for f in sorted(os.listdir(D)):
        if not f.endswith('.npz') or SKIP.search(f): continue
        z=np.load(os.path.join(D,f)); bv=float(z['bv'])
        if not(float(z['corr'])>=.8 and np.isfinite(bv) and bv>=5): continue
        lin,o=z['lin'].astype(float),z['out'].astype(float); ok=(z['clipped']<.01)&(lin.min(-1)>0)
        if ok.mean()<.3: continue
        y=lin@YW; m=meter(y); x=np.log2(np.maximum(y/m,1e-6)); v=encode(o@YW)
        ly=np.log(np.maximum(y,1e-6)); g=np.maximum(abs(np.gradient(ly,axis=0)),abs(np.gradient(ly,axis=1)))
        k=ok&(g<np.percentile(g,60))
        rng=np.percentile(x[ok],90)-np.percentile(x[ok],10)
        # slope of display code per stop where the JPEG is a midtone (code 60 to 190)
        j=k&(v>.235)&(v<.745)
        if j.sum()<400: continue
        xs,vs=x[j],v[j]; b=np.polyfit(xs,vs,1)[0]; b2=1/np.polyfit(vs,xs,1)[0]
        rows.append((rng,np.sqrt(abs(b*b2)),bv+5+np.log2(m/.104),float(np.corrcoef(xs,vs)[0,1])))
r=np.array(rows); r=r[r[:,3]>.8]
print(len(r),'scenes; midtone slope, code/255 per stop')
q=np.percentile(r[:,0],[0,25,50,75,100])
for a,b in zip(q[:-1],q[1:]):
    s=r[(r[:,0]>=a)&(r[:,0]<=b)]; print(f'scene range {a:.1f} to {b:.1f} stops: n {len(s)} slope median {np.median(s[:,1])*255:.0f} p25 {np.percentile(s[:,1],25)*255:.0f} p75 {np.percentile(s[:,1],75)*255:.0f}')
from numpy import argsort
rk=lambda v:argsort(argsort(v)); c=np.corrcoef(rk(r[:,0]),rk(r[:,1]))[0,1]
rs=np.random.default_rng(0); B=[(lambda i:np.corrcoef(rk(r[i,0]),rk(r[i,1]))[0,1])(rs.choice(len(r),len(r))) for _ in range(500)]
print('rank correlation range vs slope %.2f [%.2f, %.2f]'%(c,*np.percentile(B,[5,95])))
