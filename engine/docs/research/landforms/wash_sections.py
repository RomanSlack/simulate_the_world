# centreline cross-sections: trace channels by flow accumulation on 0.5 m lidar smoothed, then sample sections
import sys,json,numpy as np,numba as nb
from scipy import ndimage as ndi
from wash_look import load
D="/root/l6/lidar/ugrc_wasatch_2013_0p5m/"
@nb.njit(cache=True)
def fill(z):
    # iterative epsilon fill (Planchon-Darboux) by sweeps
    H,W=z.shape; w=np.full((H,W),1e9,np.float32)
    for y in range(H):
        for x in range(W):
            if y==0 or x==0 or y==H-1 or x==W-1: w[y,x]=z[y,x]
    for it in range(400):
        ch=False
        for d in range(4):
            ys=range(1,H-1) if d<2 else range(H-2,0,-1)
            xs=range(1,W-1) if d%2==0 else range(W-2,0,-1)
            for y in ys:
                for x in xs:
                    if w[y,x]>z[y,x]:
                        m=1e9
                        for a in range(-1,2):
                            for b in range(-1,2):
                                if (a or b) and w[y+a,x+b]<m: m=w[y+a,x+b]
                        v=max(z[y,x],m+1e-4)
                        if v<w[y,x]-1e-6: w[y,x]=v; ch=True
        if not ch: break
    return w
@nb.njit(cache=True)
def acc(w,order):
    H,W=w.shape; A=np.ones(H*W); R=np.full(H*W,-1,np.int64)
    for c in order:
        y=c//W;x=c%W
        if y==0 or x==0 or y==H-1 or x==W-1: continue
        best=0.0;r=-1
        for a in range(-1,2):
            for b in range(-1,2):
                if a or b:
                    s=(w[y,x]-w[y+a,x+b])/np.sqrt(a*a+b*b)
                    if s>best: best=s;r=(y+a)*W+x+b
        R[c]=r
        if r>=0: A[r]+=A[c]
    return A,R
def drain(z):
    w=fill(z); A,R=acc(w,np.argsort(-w.ravel(),kind="stable")); return w,A.reshape(z.shape),R
def lines(A,R,W,thr):
    """chains of cells from heads down"""
    ch=A.ravel()>thr; n=np.zeros(A.size,int); up=np.nonzero(ch&(R>=0))[0]; np.add.at(n,R[up],1)
    out=[];seen=np.zeros(A.size,bool)
    for h in up[n[up]==0]:
        c=h;l=[]
        while c>=0 and not seen[c]: l.append(c); seen[c]=True; c=R[c]
        if len(l)>200: out.append(np.array(l))
    return out
def sections(a,dx,thr,half=24):
    ok=np.isfinite(a); z=np.where(ok,a,np.nanmax(a)+0).astype("f4")
    zc=z[:z.shape[0]//2*2,:z.shape[1]//2*2]; zc=(zc[::2,::2]+zc[1::2,::2]+zc[::2,1::2]+zc[1::2,1::2])/4  # 1 m
    w,A,R=drain(zc); W=zc.shape[1]; res=[]
    t=np.arange(-half,half+.25,.5)
    for l in lines(A,R,W,thr):
        y,x=(l//W).astype(float),(l%W).astype(float)
        ys,xs=ndi.gaussian_filter1d(y,6),ndi.gaussian_filter1d(x,6)
        s=np.r_[0,np.cumsum(np.hypot(np.diff(ys),np.diff(xs)))]
        for q in np.arange(20,s[-1]-20,4.):
            k=int(np.searchsorted(s,q)); ty,tx=ys[min(k+3,len(ys)-1)]-ys[k-3],xs[min(k+3,len(ys)-1)]-xs[k-3]; n=np.hypot(ty,tx)
            if n==0: continue
            ny,nx=tx/n,-ty/n
            py,px=ys[k]+t*ny,xs[k]+t*nx
            if py.min()<1 or px.min()<1 or py.max()>zc.shape[0]-2 or px.max()>zc.shape[1]-2: continue
            p=ndi.map_coordinates(z,[(py*2+.5),(px*2+.5)],order=1)
            if not ndi.map_coordinates(ok.astype("f4"),[(py*2+.5),(px*2+.5)],order=0).all(): continue
            res.append((ys[k],xs[k],s[k],A[int(y[k]),int(x[k])],w[int(ys[max(k-10,0)]),int(xs[max(k-10,0)])]-w[int(ys[min(k+10,len(ys)-1)]),int(xs[min(k+10,len(ys)-1)])],)+tuple(p-p.min()))
    return t,np.array(res),A
def measure(t,P,rise=.35):
    """floor: width within `rise`*... of the bottom, connected; bank: first bench top each side"""
    out=[]
    dt=t[1]-t[0]; mid=len(t)//2
    for p in P:
        c=mid-12+int(np.argmin(p[mid-12:mid+13])); z=p-p[c]
        def side(d):
            k=c;fl=None
            while 0<=k<len(z) and z[k]<.25: k+=d
            fl=abs(k-c)*dt
            # bank: climb until slope eases under .12 over 1.5 m
            j=k
            while 0<=j+3*d<len(z) and 0<=j<len(z) and (z[j+3*d]-z[j])/(3*dt)>.12: j+=d
            top=z[min(max(j,0),len(z)-1)]
            m=max([(z[q+2*d]-z[q-0*d])/(2*dt) for q in range(min(k,j),max(k,j)+1) if 0<=q+2*d<len(z)] or [0])
            return fl,top,abs(j-k)*dt,m
        L,Rr=side(-1),side(1); out.append((L[0]+Rr[0],min(L[1],Rr[1]),max(L[1],Rr[1]),L[2],Rr[2],max(L[3],Rr[3]),min(L[3],Rr[3])))
    return np.array(out)
if __name__=="__main__":
    f=sys.argv[1]; thr=float(sys.argv[2]); a,dx,e0,n0=load(D+f+".tif")
    t,r,A=sections(a,dx,thr); P=r[:,5:]; m=measure(t,P); S=r[:,4]/20
    good=(m[:,1]>.3)&(S>0)
    print(f,"sections",len(r),"with banks",good.sum())
    for nm,v in dict(area=r[good,3],slope=S[good],floor=m[good,0],lowbank=m[good,1],highbank=m[good,2],steep=np.degrees(np.arctan(m[good,5])),gentle=np.degrees(np.arctan(m[good,6]))).items(): print("  %-9s"%nm,np.round(np.quantile(v,[.1,.25,.5,.75,.9]),3))
    g=m[good]; 
    print("  floor/lowbank",np.round(np.quantile(g[:,0]/g[:,1],[.1,.25,.5,.75,.9]),2),"corr lnA lnfloor",np.round(np.corrcoef(np.log(r[good,3]),np.log(g[:,0]+.1))[0,1],2))
    np.savez(f+".npz",r=r,m=m,t=t,S=S,A=A)
