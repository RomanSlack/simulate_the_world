"""lane light: shaded land against the sky (linear), by distance. DIR"""
import json, sys, numpy as np
d=sys.argv[1]; s=d+"/shot-00000"; v=json.load(open(s+".view.json")); w,h=v["w"],v["h"]
hdr=np.fromfile(s+".hdr.f16x4","<f2").reshape(h,w,4)[...,:3].astype(float); sun=np.fromfile(s+".sunvis.f32","<f4").reshape(h,w)
dep=np.fromfile(s+".depth.f32","<f4").reshape(h,w); sv=np.fromfile(s+".skyvis.u8x4","u1").reshape(h,w,4)[...,2]/255.
Y=np.array([.2126,.7152,.0722]); vp=np.array(v["view_proj_rte_cols"]).reshape(4,4).T; near=1.0/max(1e-9,1)
inv=np.linalg.inv(vp); yy,xx=np.mgrid[0:h,0:w]; nd=np.stack([(xx+.5)/w*2-1,1-(yy+.5)/h*2,np.maximum(dep,1e-12),np.ones((h,w))],-1)
p=nd@inv.T; dist=np.linalg.norm(p[...,:3]/p[...,3:],axis=-1); sky=np.median(hdr[(dep<=0)].reshape(-1,3),0); L=hdr@Y; print("sky",sky.round(4))
for a,b in ((0,1500),(1500,3000),(3000,4500),(4500,8000),(8000,30000)):
    m=(dep>0)&(dist>=a)&(dist<b); q=m&(sun<.03); l=m&(sun>.97)
    if q.sum()<300: continue
    c=np.median(hdr[q],0); g=np.median(hdr[l],0) if l.any() else c*0
    print(f"{a:5d}-{b:5d} m shaded {q.sum()/m.sum():.2f} Y/sky p10 {np.percentile(L[q],10)/(sky@Y):.3f} p50 {np.median(L[q])/(sky@Y):.3f} rgb/g {(c/c[1]).round(2)} skyvis {sv[q].mean():.2f} | lit Y/sky {(g@Y)/(sky@Y):.3f} rgb/g {(g/max(g[1],1e-9)).round(2)}")
