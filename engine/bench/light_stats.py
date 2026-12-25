"""lane light: OUT: per render: jpg, gpu errors, range / floor / sky linear medians, then deletes the dumps (KEEP=1 keeps)"""
import sys,json,glob,os,numpy as np
from PIL import Image
O=sys.argv[1]
for r in sorted(glob.glob(O+"/raw/*/")):
    n=r.rstrip("/").split("/")[-1]; s=r+"shot-00000."
    if not os.path.exists(s+"ppm"): continue
    Image.open(s+"ppm").save(f"{O}/{n}.jpg",quality=92); v=json.load(open(s+"view.json")); w,h=v["w"],v["h"]
    H=np.fromfile(s+"hdr.f16x4","<f2").reshape(h,w,4)[...,:3].astype(float); d=np.fromfile(s+"depth.f32","<f4").reshape(h,w); sv=np.fromfile(s+"sunvis.f32","<f4").reshape(h,w)
    log=open(r+"log.txt").read(); m=(d>0); m[int(.574*h):]=False; f=(d>0); f[:int(.65*h)]=False
    print(n,"gpu errors",log.count("wgpu error"),"nan",int(np.isnan(H).sum())); print("  ",[l for l in log.splitlines() if l.startswith("stw: light")][-1:])
    q=lambda a: np.median(a,0).round(4) if len(a) else None
    print("   range",q(H[m]),"vis %.3f"%sv[m].mean(),"| floor",q(H[f]),"vis %.3f"%sv[f].mean(),"| sky",q(H[d<=0]))
    if os.environ.get("KEEP")!="1":
        for x in glob.glob(r+"shot*"): os.remove(x)
