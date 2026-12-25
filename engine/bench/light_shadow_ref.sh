#!/bin/bash
# OUT: engine light.sun_vis of every render in OUT/raw against the CPU ray cast (shadow-ref) of render `a`
cd "$(dirname "$0")/.."; O=$1
cargo build --release -p stw-lighting-gi --example shadow-ref 2>&1 | grep -E "^error" -A6
RAYON_NUM_THREADS=6 nice -n 10 $CARGO_TARGET_DIR/release/examples/shadow-ref $O/raw/a/shot-00000 --stride 4 --ss 2 --min-dist 500 2>&1 | tail -2
python3 - $O <<'P'
import sys,json,glob,numpy as np
O=sys.argv[1]; s=O+"/raw/a/shot-00000."; v=json.load(open(s+"view.json")); w,h=v["w"],v["h"]
R=np.fromfile(s+"ref.f32","<f4").reshape(6,h,w); V=R[0]; D=R[5]; ok=np.isfinite(V)
bands=((500,2500),(2500,4000),(4000,9000),(9000,16000),(16000,40000))
print("ref shadow",*["%d-%d m %.3f (n %d)"%(a,b,1-V[ok&(D>=a)&(D<b)].mean(),(ok&(D>=a)&(D<b)).sum()) for a,b in bands if (ok&(D>=a)&(D<b)).sum()>200])
for r in sorted(glob.glob(O+"/raw/*/shot-00000.sunvis.f32")):
    E=np.clip(np.fromfile(r,"<f4").reshape(h,w),0,1); t=[]
    for a,b in bands:
        m=ok&(D>=a)&(D<b)
        if m.sum()<200: continue
        es,rs=E[m]<.5,V[m]<.5
        t.append("%.3f iou %.2f false %.3f"%(1-E[m].mean(),(es&rs).sum()/max((es|rs).sum(),1),(es&~rs).mean()))
    print(r.split("/")[-2],t)
P
