#!/bin/bash
P=40.701214,-111.858794
v(){ n=$1; shift; bench/light_iso.sh out/blk $n STW_DUMP_LIGHT=1 $EX --stand $P,156,2 --utc 2012-06-25T21:00 --taa off --clouds "$@" >/dev/null; python3 - $n <<'P'
import numpy as np,sys,os
s=f"out/blk/raw/{sys.argv[1]}/shot-00000."; h,w=1080,1920
H=np.fromfile(s+"hdr.f16x4","<f2").reshape(h,w,4).astype(float); d=np.fromfile(s+"depth.f32","<f4").reshape(h,w); Y=H[...,:3]@np.array([.2126,.7152,.0722]); box=np.zeros((h,w),bool); box[560:]=1
m=box&(Y<0.0015); print(sys.argv[1],"black",m.sum(),"nan",np.isnan(Y).sum(), end=" ")
if os.path.exists(s+"app.surface_ldr"):
    l=np.fromfile(s+"app.surface_ldr","u1").reshape(h,w,4); g=np.fromfile(s+"grass.surface","<f2").reshape(h,w,4).astype(float)
    print("ldr zero rgb in land",(box&(l[...,:3].max(-1)==0)).sum(),"alpha zero in land",(box&(l[...,3]==0)).sum(), "black&ldr0",(m&(l[...,:3].max(-1)==0)).sum())
    yy,xx=np.nonzero(m)
    for i in np.linspace(0,max(len(yy)-1,0),8).astype(int)[:len(yy)]: y,x=yy[i],xx[i]; print("  ",x,y,"near/d",d[y,x],"hdr",H[y,x,:3],"ldr",l[y,x],"grass",g[y,x].round(3),"left px",l[y,max(x-6,0)],g[y,max(x-6,0)].round(3))
print()
P
rm -f out/blk/raw/$n/shot*; }
M="--rock --forest --materials analytic"
EX=STW_DUMP_EXTRA=grass.surface:8,app.surface_ldr:4 v all --trees --grass --shrubs $M
EX=STW_X=1
v notrees --grass --shrubs $M & v noshrubs --trees --grass $M & wait
v nograss --trees --shrubs $M & v nomat --trees --grass --shrubs --rock --forest & wait
python3 - <<'P'
import json,re
t=open("out/blk/raw/all/log.txt").read(); j=t[t.index("summary {")+8:]
d=json.loads(j); 
def f(o,p=""):
    if isinstance(o,dict):
        for k,x in o.items(): f(x,p+"/"+k)
    elif "grass" in p or "shrub" in p or "flower" in p or "surface" in p: print(p,o if not isinstance(o,list) else o[:2])
f(d)
P
