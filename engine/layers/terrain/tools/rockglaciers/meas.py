import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from rgl import *
from scipy.ndimage import zoom
def coarse(h,b=32):
    # block means of 32 m, joined by a cubic spline: what the 30 m survey holds
    n=h.shape[0]//b;m=h.reshape(n,b,n,b).mean((1,3))
    y=(np.arange(n*b)+.5)/b-.5
    return map_coordinates(m,np.meshgrid(y,y,indexing='ij'),order=3,mode='nearest')
def octs(h):
    a=h;o=[]
    while a.shape[0]>=2 and a.shape[0]%2==0:
        b=(a[::2,::2]+a[1::2,::2]+a[::2,1::2]+a[1::2,1::2])/4;o.append(np.sqrt(np.mean((a-b.repeat(2,0).repeat(2,1))**2)));a=b
    return o
def slopes(h):
    gx=(h[1:-1,2:]-h[1:-1,:-2])/2;gy=(h[2:,1:-1]-h[:-2,1:-1])/2
    return np.degrees(np.arctan(np.hypot(gx,gy)))
def inside(poly,x,y):
    c=False;n=len(poly)
    for i in range(n):
        (a,b),(p,q)=poly[i],poly[i-1]
        if (b>y)!=(q>y) and x<(p-a)*(y-b)/(q-b)+a: c=not c
    return c
def stat(E,N,s=128,pad=64):
    H=win(E,N,s+2*pad)
    if not np.isfinite(H).all(): return None
    C=coarse(H);r=(H-C)[pad:-pad,pad:-pad];h=H[pad:-pad,pad:-pad];c=C[pad:-pad,pad:-pad]
    gy,gx=np.gradient(c);gy=-gy;g=np.hypot(gx,gy)+1e-6;dx,dy=-gx/g,-gy/g
    f=gaussian_filter(r,1.5);fy,fx=np.gradient(f);fy=-fy
    u=fx*dx+fy*dy;v=-fx*dy+fy*dx
    # structure tensor in the fall frame; spectrum along the mean fall
    A=np.sqrt((u*u).mean()/(v*v).mean())
    D=np.array([dx.mean(),dy.mean()]);D/=np.linalg.norm(D);k=np.arange(-s//2,s//2)
    U,V=np.meshgrid(k*.7,k*.7,indexing='ij');X=U*D[0]-V*D[1];Y=U*D[1]+V*D[0]
    def ps(a):
        a=a-a.mean(0);w=np.hanning(s)[:,None];P=(abs(np.fft.rfft(a*w,axis=0))**2).mean(1);q=np.fft.rfftfreq(s,.7);return q,P
    R=map_coordinates(r,[s/2-Y,s/2+X],order=1,mode='nearest');q,Pu=ps(R);_,Pv=ps(R.T)
    m=(q>1/40)&(q<1/6);pk=1/q[m][np.argmax((Pu*q)[m])]
    # wavelength at the energy centroid
    ce=1/((Pu*q)[m].sum()/Pu[m].sum())
    lam=((r-r.mean())**3).mean()/r.std()**3
    return dict(sl=np.degrees(np.arctan(g.mean())),el=h.mean(),A=A,rms=r.std(),skew=lam,pk=pk,ce=ce,band=np.sqrt(Pu[m].sum()/Pv[m].sum()),oct=[round(float(x),3) for x in octs(r)[:5]],q=np.quantile(slopes(h),[.1,.5,.9,.99]).round(1).tolist(),qc=np.quantile(slopes(c),[.1,.5,.9]).round(1).tolist())
def split(E,N): return 'test' if (int(E//1000)+int(N//1000))%3==0 else 'fit'
def show(t,E,N,d): print(t,'%.0f %.0f %s'%(E,N,split(E,N)),'none' if d is None else 'el%5.0f sl%3.0f A%.2f band%.2f rms%.2f skew%+.2f pk%4.0f ce%4.0f oct%s q%s qc%s'%(d['el'],d['sl'],d['A'],d['band'],d['rms'],d['skew'],d['pk'],d['ce'],d['oct'],d['q'],d['qc']),flush=True)
