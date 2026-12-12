"""water-rivers-0010: numpy twin of river_aeration (shaders/rivers.slang) for calibration.

Samples the field over a synthetic reach and prints the fully aerated share (a > 0.7), the full +
partial share (a > 0.15), the reach albedo (water 0.05, dense whitewater 0.5) and the far-field
mean, to compare with Dufficy, Eaton and Moore 2024 (docs/research/creek-surface-optics.md).
The noise and hash are bit-for-bit the shader's (gnoise, hash3). Streak advection is left out
(it does not change the statistics). Run: python -I aeration_calib.py
"""
import numpy as np

M = 0xffffffff
def hash3(px,py,s):
    px=np.asarray(px,np.int64)&M; py=np.asarray(py,np.int64)&M
    h=((px*0x8da6b343)&M) ^ ((py*0xd8163841)&M) ^ (((s+0x9e3779b9)*0xcb1ab31f)&M)
    h=h&M; h^=h>>16; h=(h*0x7feb352d)&M; h^=h>>15; h=(h*0x846ca68b)&M; h^=h>>16; return h
def gnoise(x,y,s):
    ix=np.floor(x); iy=np.floor(y); fx=x-ix; fy=y-iy
    ux=fx**3*(fx*(fx*6-15)+10); uy=fy**3*(fy*(fy*6-15)+10)
    px=ix.astype(np.int64); py=iy.astype(np.int64); v=[]
    for k in range(4):
        ox,oy=k&1,k>>1
        a=(hash3(px+ox,py+oy,s)&0xffff)/65536*2*np.pi
        v.append(np.cos(a)*(fx-ox)+np.sin(a)*(fy-oy))
    va,vb,vc,vd=v
    return va+ux*(vb-va)+uy*(vc-va)+ux*uy*(va-vb-vc+vd)
def h01(k,seed=53): return (hash3(k,0,seed)&0xffff)/65536
P=dict(H=0.5, TAIL=0.9, CORE_LO=0.75, CORE_M=0.5, STREAK=(1.2,0.2), SGAIN=1.8, RIFFLE=0.5)
def field(chain_s, across, L, d_mean, hw, I, p=P, tau=0.0, u_mean=1.4):
    kc=chain_s/L; k=np.floor(kc); u=kc-k
    jk=0.2+0.6*h01(k.astype(np.int64)); jp=0.2+0.6*h01(k.astype(np.int64)-1); jn=0.2+0.6*h01(k.astype(np.int64)+1)
    x=np.where(u>=jk,(u-jk)*L,(u+1-jp)*L); xn=np.where(u>=jk,(u-1-jn)*L,(u-jk)*L)
    Lr=4.7*p['H']; Lt=6*(d_mean+p['H'])
    core=np.maximum(np.exp(-2*(x/Lr)**2), np.clip((xn+0.4)/0.4,0,1)**2*(3-2*np.clip((xn+0.4)/0.4,0,1)))
    tail=np.exp(-x/Lt)
    m=np.clip(0.5+p['SGAIN']*gnoise((chain_s-u_mean*tau)/p['STREAK'][0], across/p['STREAK'][1], 61),0,1)
    lat=1-0.5*np.clip((np.abs(across)/hw-0.6)/0.4,0,1)
    a=np.clip(I*(core*(p['CORE_LO']+p['CORE_M']*m)+p['TAIL']*tail*2*m)*lat,0,1)
    Pbar=(0.6267*Lr+p['TAIL']*Lt*(1-np.exp(-L/Lt)))/L
    return a, Pbar, lat
if __name__=='__main__':
    for name,L,d,hw,I in [('BCC step-pool eD0.79',8.7,0.53,4.35,0.85),('step-pool low eD0.3',8.7,0.4,4.35,0.5),('pool-riffle valley',6*6,0.6,3,0.5*0.1)]:
        s=np.random.default_rng(0).uniform(0,3000,400000); n=np.random.default_rng(1).uniform(-hw,hw,400000)
        a,Pbar,lat=field(s,n,L,d,hw,I)
        alb=0.05+(0.5-0.05)*a
        far = 2 * (1 - np.exp(-0.5 * I * Pbar * lat)).mean()
        print(name, 'far fit', round(float(far), 3), 'full(a>0.7)', round((a > 0.7).mean(), 3), 'ww(a>0.15)', round((a > 0.15).mean(), 3), 'mean a', round(a.mean(), 3), 'albedo', round(alb.mean(), 3))
