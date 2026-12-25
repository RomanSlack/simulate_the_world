"""lane light: linear colour.hdr, sun_vis, sky_vis over boxes of a dumped still. DIR name=x0,y0,x1,y1 ..."""
import json, sys, numpy as np
d=sys.argv[1]; s=d+"/shot-00000"; v=json.load(open(s+".view.json")); w,h=v["w"],v["h"]
hdr=np.fromfile(s+".hdr.f16x4","<f2").reshape(h,w,4)[...,:3].astype(float)
sun=np.fromfile(s+".sunvis.f32","<f4").reshape(h,w); sky=np.fromfile(s+".skyvis.u8x4","u1").reshape(h,w,4)/255.
dep=np.fromfile(s+".depth.f32","<f4").reshape(h,w)
for a in sys.argv[2:]:
    n,b=a.split("="); x0,y0,x1,y1=map(int,b.split(",")); q=np.s_[y0:y1,x0:x1]
    m=hdr[q].reshape(-1,3).mean(0)
    print(f"{n:12s} hdr {m[0]:.4f} {m[1]:.4f} {m[2]:.4f} Y {m@[.2126,.7152,.0722]:.4f} sun_vis {sun[q].mean():.3f} [{sun[q].min():.2f},{sun[q].max():.2f}] sky_vis.z {sky[q][...,2].mean():.3f} w {sky[q][...,3].mean():.3f} dep {np.median(dep[q]):.2e}")
