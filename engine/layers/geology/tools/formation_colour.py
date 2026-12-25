#!/usr/bin/env python3
"""Colour of the rock of each formation as the satellites saw it: terrain's June albedo in cells of the
rock field, by rock fraction (ADR 0253). The medians over half rock are `seen` in src/formation_table.rs.

  formation_colour.py FORM_DIR   (F18.form and formation.json of build_formation.py)"""
import json
import os
import struct
import sys
import numpy as np
D = os.environ.get("STW_DATA", "/data/stw") + "/derived"
raw=open(D+"/geology/rock/v21q/R18.pages","rb").read(); n=struct.unpack("<I",raw[12:16])[0]
pages=np.frombuffer(raw,"<u4",3*n,20).reshape(n,3); c=np.frombuffer(raw,np.uint8,n*4096*4,20+12*n).reshape(n,4096,4)
f=c[...,0]/255.; lith=c[...,3]&15
b=open(sys.argv[1] + "/F18.form","rb").read(); form=np.frombuffer(b,np.uint8,n*4096,12+12*n).reshape(n,4096)
fh=open(D+"/terrain/albedo/v4-june/A18.pages","rb"); fh.read(8); l,m,side=struct.unpack("<III",fh.read(12)); keys={tuple(k):i for i,k in enumerate(np.frombuffer(fh.read(12*m),"<u4").reshape(m,3).tolist())}
mm=np.memmap(D+"/terrain/albedo/v4-june/A18.pages","<u2","r",20+12*m,(m,side,side,4)); bb=(side-64)//2
alb=np.full((n,4096,3),np.nan)
for k,p in enumerate(pages.tolist()):
    i=keys.get(tuple(p))
    if i is not None: alb[k]=(mm[i,bb:bb+64,bb:bb+64,:3]/65535.).reshape(4096,3)
CODE=json.load(open(sys.argv[1] + "/formation.json"))["codes"]
Y=np.array([.2126,.7152,.0722]); rng=np.random.default_rng(1)
def fit(m):
    # rho = f A + (1-f) R, least squares per channel; blocks of whole pages for the error
    x=np.stack([f[m],1-f[m]],1); return np.linalg.lstsq(x,alb[m],rcond=None)[0][0]
print("formation, cells f>.1, f>.5 | fitted rock rgb, sd over page resamples | median rgb at f>.5 | median f>.5 luminance")
for k,code in list(CODE.items())+[("class%d unnamed"%q,q) for q in (2,3,4,5,7)]:
    s=(form==code) if code>15 else ((form==0)&(lith==code))
    m=s&(f>.1)&np.isfinite(alb[...,0])
    p=m&(f>.5)
    if m.sum()<60: continue
    A=fit(m); pg=np.flatnonzero(m.any(1)); B=[]
    for _ in range(40):
        q=rng.choice(pg,len(pg)); idx=np.concatenate([[(j,i) for i in np.flatnonzero(m[j])] for j in q]); a,bq=idx[:,0],idx[:,1]
        x=np.stack([f[a,bq],1-f[a,bq]],1); B.append(np.linalg.lstsq(x,alb[a,bq],rcond=None)[0][0])
    md=np.median(alb[p],0) if p.sum()>9 else np.full(3,np.nan)
    print(f"{k:26s} {m.sum():6d} {p.sum():5d} | {A.round(3)} sd {np.std(B,0).round(3)} | {md.round(3)} | {md@Y:.3f}")
