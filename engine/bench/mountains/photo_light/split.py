import sys,json,warnings,numpy as np
from scipy import ndimage
from PIL import Image
warnings.filterwarnings('ignore')
v,dec=sys.argv[1:3]; key=sys.argv[3] if len(sys.argv)>3 else 'eng'
K={k:x.astype(np.float64) for k,x in np.load(f'pk_{v}.npz').items()}; Lg=np.load(f'li_{v}.npz'); H=json.load(open(f'haze/{v}.json'))
M=Lg['M']; d=K['d']/1000; LUM=np.array([.2126,.7152,.0722]); sel=json.load(open('geom.json'))[v]['el']
def dorf(y):
    s=np.where(y<=.0031308,12.92*y,1.055*np.clip(y,1e-9,None)**(1/2.4)-.055); n,k=1.0976,.2343; a=np.clip(s/(1+k**n),1e-6,1-1e-6); return k*(a/(1-a))**(1/n)
f=dorf if dec=='dorf' else (lambda y:y)
R=ndimage.binary_dilation(M,structure=np.ones((31,1)))&~M&(K['sky']>.95)&(K['wires']<.05)&~np.isfinite(d)
T=H['targets']; km=[t['distance_km'] for t in T]
g=lambda k,c:np.interp(d,km,[t[k][c] for t in T])
ed=np.array(H['edir_rgb'])/np.sin(np.radians(sel)); en=np.array(H['edn_rgb']); wb=ed*np.sin(np.radians(sel))+en; wb/=wb@LUM
Tr=np.stack([g('transmittance_rgb',c) for c in range(3)],-1); Lp=np.stack([g('inscatter_rgb',c) for c in range(3)],-1)/wb
skyY=np.mean([t['sky_above_rgb'] for t in T],0)/wb@LUM; ed,en=ed/wb,en/wb
E=ed*(Lg['vis']*Lg['cos'])[...,None]+en*Lg['svf'][...,None]; EY=E@LUM; sunf=Lg['vis']*Lg['cos']
cast={'vv009':np.array([1/1.31,1,1.35/1.31])}.get(v,np.ones(3)) # photo camera cast, neutral boxes (ADR 0035)
X={}
for nm,k in(('photo','photo'),('engine',key)):
    x=f(K[k])/(cast if nm=='photo' else 1); X[nm]=x/np.median(x[R]@LUM)*skyY
sh=ndimage.binary_erosion(Lg['vis']<.05,iterations=1); lit=ndimage.binary_erosion(Lg['vis']>.95,iterations=1)
bins=[('cast shadow',sh),('sun, cos<.45',lit&(Lg['cos']>.05)&(Lg['cos']<.45)),('cos .45-.75',lit&(Lg['cos']>=.45)&(Lg['cos']<.75)),('cos >.75',lit&(Lg['cos']>=.75))]
def otsu(a):
    h,e=np.histogram(a,200,(np.percentile(a,1),np.percentile(a,99))); c=(e[1:]+e[:-1])/2; w=h.cumsum(); m=(h*c).cumsum(); s=(m[-1]*w/w[-1]-m)**2/(w*(w[-1]-w)+1e-9); return c[np.argmax(s)]
print(f'== {v} {dec} {key}: T(Y) {np.median(Tr[M]@LUM):.3f}  path/sky {np.median(Lp[M]@LUM)/skyY:.3f}  shade share {sh[M].mean():.3f}')
S={}
for n,x in X.items():
    o=(x-Lp)/Tr; Y=np.clip(o@LUM,1e-3*skyY,None); gr=np.log(np.clip(o[...,1],1e-3,None)/np.clip(o[...,0],1e-3,None)); br=np.log(np.clip(o[...,2],1e-3,None)/np.clip(o[...,0],1e-3,None))
    t=otsu(gr[M&lit]); veg=gr>t; S[n]=dict(Y=Y,veg=veg,gr=gr,br=br,Yh=np.clip(x@LUM,1e-3,None),o=o)
    ly,le=np.log(Y[M]),np.log(EY[M]); 
    b8=lambda a:ndimage.uniform_filter(np.where(M,a,0),9)/np.maximum(ndimage.uniform_filter(M.astype(float),9),1e-6)
    a,c=b8(np.log(Y))[M],b8(np.log(EY))[M]; b=np.polyfit(c,a,1)[0]; cv=np.cov(c,a)
    print(f'{n:7s} thr lnG/R {t:.2f} veg share {veg[M].mean():.2f} | std lnY as seen {np.log(S[n]["Yh"][M]).std():.3f} haze removed {ly.std():.3f}, 9-cell {a.std():.3f}; std lnE {c.std():.3f} slope {b:.2f} r2 {np.corrcoef(c,a)[0,1]**2:.3f} | rho Y rock {np.pi*np.median((Y/EY)[M&lit&~veg]):.3f} veg {np.pi*np.median((Y/EY)[M&lit&veg]):.3f}')
D={};w={}
for ci,cn in((False,'rock/soil'),(True,'plants')):
    for i,(bn,m) in enumerate(bins):
        q={}
        for n in S:
            mm=M&m&(S[n]['veg']==ci); q[n]=(mm.sum(),np.median(np.log(S[n]['Y'][mm])) if mm.sum()>150 else np.nan,np.median(S[n]['gr'][mm]) if mm.sum() else np.nan,np.median(S[n]['br'][mm]) if mm.sum() else np.nan)
        D[ci,i]=(q['photo'][1],q['engine'][1],np.median(np.log(EY[M&m])) if (M&m).any() else np.nan); w[ci,i]=(q['photo'][0]+q['engine'][0])/2
        print(f'  {cn:9s} {bn:13s} share ph {q["photo"][0]/M.sum():.3f} en {q["engine"][0]/M.sum():.3f} lnY ph {q["photo"][1]:.2f} en {q["engine"][1]:.2f} model lnE {D[ci,i][2]:.2f} | G/R ph {np.exp(q["photo"][2]):.2f} en {np.exp(q["engine"][2]):.2f} B/R ph {np.exp(q["photo"][3]):.2f} en {np.exp(q["engine"][3]):.2f}')
NS=len(sys.argv)>4
k=[c for c in D if not (NS and c[1]==0) and np.isfinite(D[c][0]-D[c][1])]; W=np.array([w[c] for c in k],float); W/=W.sum(); z=np.array([D[c][0]-D[c][1] for c in k]); z0=z-W@z
A=np.array([[float(c[0]) ]+[float(c[1]==i) for i in range(4)] for c in k])
def ss(cols):
    B=np.c_[np.ones(len(k)),A[:,cols]]; s=np.sqrt(W)[:,None]; p=B@np.linalg.lstsq(B*s,z0*s[:,0],rcond=None)[0]; return W@p**2
tot=W@z0**2; m,l,bo=ss([0]),ss([1,2,3,4]),ss([0,1,2,3,4])
print(f'  level (exposure) {W@z:+.2f}; cell gap rms {np.sqrt(tot):.3f}; shares by Shapley: material {((m+bo-l)/2)/tot:.2f} light {((l+bo-m)/2)/tot:.2f} material-by-light {1-bo/tot:.2f}')
# placement: same class in both?
a,b=S['photo']['veg'][M],S['engine']['veg'][M]; print(f'  same class on same pixel {np.mean(a==b):.2f} (chance {a.mean()*b.mean()+(1-a.mean())*(1-b.mean()):.2f})')
if dec=='dorf' and key=='eng':
    r=[np.where(M[...,None],np.where(S[n]['veg'][...,None],[60,160,60],[210,170,140])*np.clip(np.pi*S[n]['Y']/EY/.35,.15,1)[...,None]**.45,20).astype(np.uint8) for n in S]; rows=np.nonzero(M.any(1))[0]; im=np.concatenate([x[rows[0]:rows[-1]] for x in r],0); Image.fromarray(im).save(f'cls_{v}.jpg',quality=88)
