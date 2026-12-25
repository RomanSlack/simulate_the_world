"""Replays the display step (curve, shoulder, exposure, local tone) on raw buffers of exposure_views.sh.

Compares display candidates without a build; it matched four live renders to 1 code on average
(2026-12-25). Candidates only: a replay is not a render of the engine. Run on a pod:
  python display_replay.py   (reads R/<view>/shot-00000.{hdr.f16x4,depth.f32,ppm})
"""
import re,sys,numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter,uniform_filter
import os
R=os.environ.get('R','/root/clouds-disp/'); Y=np.array([.2126,.7152,.0722]); n=1.0976; kn=.2343**n; ISO=.104
def dorf(x):
    q=np.maximum(x,0)**n; c=q/(q+kn)*(1+kn); r=1-.2*np.exp(-1.02*np.log2(np.maximum(x,.437)/.437)); return np.where(c>.8,r,c)
def inv(s):
    s=np.clip(s,1e-4,.8); q=s*kn/(1+kn-s); return q**(1/n)
def load(v):
    H=np.fromfile(R+v+'/shot-00000.hdr.f16x4',np.float16).reshape(1080,1920,4)[...,:3].astype(np.float32)
    b=open(R+v+'/shot-00000.ppm','rb').read(); I=np.frombuffer(b[-1080*1920*3:],np.uint8).reshape(1080,1920,3)
    k=[]
    for c in range(3):
        m=(I[...,c]>70)&(I[...,c]<195)&(H[...,c]>0); k.append(np.median(inv(I[...,c][m]/255.)/H[...,c][m]))
    X=H*np.array(k,np.float32)          # signal in curve units: 1.4677*0.104 = metered level
    P=dorf(X)*255; e=np.abs(P-I).mean(); return X,I,k,e,np.fromfile(R+v+'/shot-00000.depth.f32',np.float32).reshape(1080,1920)
M=1.4677*ISO
def develop(X,pb=2.70,pw=2.28,mb=1.4,mw=1.2):
    u=X/M; l=np.maximum(u@Y,1e-9); lo,hi=np.percentile(l,[1,99]); ba,wa=max(-np.log2(lo),.1),max(np.log2(hi),.1)
    y=np.clip(pb/ba,1,mb)-1; w=np.clip(pw/wa,1,mw)-1
    f=lambda u:np.maximum(u,0)*(1+w*np.minimum(np.maximum(u,0)/wa,1))-np.maximum(-u,0)*(1+y*np.minimum(np.maximum(-u,0)/ba,1))
    U=np.log2(np.maximum(u,1e-9)); L=np.log2(l)[...,None]; return M*2**(.5*(f(U)+U+f(L)-L))
def guided(L,r,eps):
    m=uniform_filter(L,r); v=uniform_filter(L*L,r)-m*m; a=v/(v+eps); b=m*(1-a); return uniform_filter(a,r)*L+uniform_filter(b,r)
def local(X,c,ev=0.):
    # base (edge keeping) contrast scaled by c around the metered level, detail untouched
    L=np.log2(np.maximum(X@Y,1e-6)/M).astype(np.float32); B=guided(L,121,.25); return X*(2**((c-1)*B+ev))[...,None]
def report(tag,v,X,save=False):
    P=np.clip(dorf(X)*255,0,255); L=P@Y; o='%-26s %-12s'%(tag,v)
    if v=='owner':
        g=np.concatenate([L[190:370,700:1000].ravel(),L[120:240,1110:1420].ravel()]); o+=' clouds p5 %.0f p25 %.0f p50 %.0f p95 %.0f'%tuple(np.percentile(g,[5,25,50,95]))+' white %.1f%%'%(100*(P[:400]>=253.5).all(-1).mean())+' grass %.0f'%np.median(L[720:])+' blue sky %.0f'%np.median(L[40:90,900:1300])
    if v=='olympus-air': o+=' top strip >=250 %.1f%%'%(100*(P[:160]>=250).all(-1).mean())+' land p50 %.0f'%np.median(L[500:])
    if v=='valley-trees': o+=' grass %.0f'%np.median(L[800:])+' trees p10 %.0f p50 %.0f p90 %.0f'%tuple(np.percentile(L[580:700,775:1150],[10,50,90]))
    if v=='owner-lowsun': o+=' ground %.0f'%np.median(L[720:])+' cloud underside b/r %.2f'%(lambda q:q[2]/q[0])(P[60:180,120:560].reshape(-1,3).mean(0))+' code %.0f'%L[60:180,120:560].mean()
    print(o)
    if save: Image.fromarray(P.astype(np.uint8)).save(f'{R}{tag}-{v}.jpg',quality=90)
if __name__=='__main__':
    for v in ('owner','olympus-air','valley-trees','owner-lowsun'):
        X,I,k,e,D=load(v); print(v,'fit gains',np.round(k,3),'mean abs code error against the real render %.2f'%e)
        report('B',v,X,True)
        for ev in (-.3,-.5): report('B ev%+.1f'%ev,v,X*2**ev)
        report('B develop(b2)',v,develop(X))
        for c in (.85,.75,.65): report('B local %.2f'%c,v,local(X,c),c==.75)
        report('B local 0.75 ev-0.3',v,local(X,.75,-.3),True)
