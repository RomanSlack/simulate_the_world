# sea_glint (terrain.slang) against the near water's glint (ocean brdf.rs: lakes.slang uses the same), same wind, no gusts
import numpy as np
from math import erfc
E=lambda x: (lambda t: np.where(x>=0,t,2-t))((lambda z,t: t*np.exp(-z*z-1.26551223+t*(1.00002368+t*(.37409196+t*(.09678418+t*(-.18628806+t*(.27886807+t*(-1.13520398+t*(1.48851587+t*(-.82215223+t*.17087277))))))))))(np.abs(x),1/(1+.5*np.abs(x)))); pi=np.pi
mv=(np.arange(400)+.5)/400; ph=(np.arange(480)+.5)/480*2*pi
MV,PH=np.meshgrid(mv,ph,indexing='ij'); sv=np.sqrt(1-MV**2); V=np.stack([sv*np.cos(PH),sv*np.sin(PH),MV],-1); dw=2*pi/MV.size
def lam(cos,a2):  # a2 = 2 sigma^2 along the direction
    a=cos/np.maximum(np.sqrt(np.maximum((1-cos**2)*a2,0)),1e-9); return np.where(a>6,0,.5*(np.exp(-a*a)/(a*np.sqrt(pi))-E(np.minimum(a,20))))
def lamfit(cos,s2):
    a=cos/np.maximum(np.sqrt(np.maximum((1-cos**2)*s2,0)),1e-9); return np.where(a<1.6,np.maximum(1-1.259*a+.396*a*a,0)/(3.535*a+2.181*a*a),0)
def fresnel(c,n=1.3395):
    g=np.sqrt(n*n+c*c-1); return .5*((g-c)/(g+c))**2*(1+((c*(g+c)-1)/(c*(g-c)+1))**2)
def sea(L,s2,smith,cap):
    H=L+V; H/=np.linalg.norm(H,axis=-1,keepdims=True); cb2=np.maximum(H[...,2]**2,1e-4); hv=np.clip((H*V).sum(-1),0,1)
    r=(.021+.979*(1-hv)**5)*np.exp(-(1-cb2)/(cb2*s2))/(4*s2*np.maximum(MV,cap)*cb2*cb2)
    if smith: r=r/(1+lamfit(L[2],s2)+lamfit(MV,s2))
    return r
def near(L,W,az):
    su,sc=max(3.16e-3*W,1e-3),.003+1.92e-3*W
    H=L+V; H/=np.linalg.norm(H,axis=-1,keepdims=True); zx,zy=-H[...,0]/H[...,2],-H[...,1]/H[...,2]
    c,s=np.cos(az),np.sin(az); zu,zc=zx*c+zy*s,-zx*s+zy*c
    p=np.exp(-.5*(zu**2/su+zc**2/sc))/(2*pi*np.sqrt(su*sc)); al=lambda x,y:2*(su*((x*c+y*s)**2)+sc*((-x*s+y*c)**2))/np.maximum(x*x+y*y,1e-12)
    return pi*fresnel((H*V).sum(-1))*p/(4*MV*H[...,2]**4)/(1+lam(L[2],al(L[0],L[1]))+lam(MV,al(V[...,0],V[...,1])))
def stat(r,L): # reflected share of the beam; solid angle above half of the brightest (sr)
    return (r*MV).sum()*dw/pi/L[2], (r>r.max()/2).sum()*dw, r.max()
print('sun from vertical, wind | reflected share: now, +Smith cap .1, +Smith cap .001, near(mean of 4 wind azimuths) | half-peak solid angle same order | peak')
for W in (3,8,14):
    for t in (20,45,60,70,75,80,85,88):
        L=np.array([np.sin(np.radians(t)),0,np.cos(np.radians(t))]); s2=.003+.00512*W
        a=[stat(r,L) for r in (sea(L,s2,0,.1),sea(L,s2,1,.1),sea(L,s2,1,1e-3))]
        n=np.mean([stat(near(L,W,z),L) for z in (0,pi/4,pi/2,3*pi/4)],0)
        a.append(n)
        print(t,W,'|',*['%.4f'%x[0] for x in a],'|',*['%.4f'%x[1] for x in a],'|',*['%.3f'%x[2] for x in a],flush=True)
