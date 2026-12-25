import json,math,numpy as np,sys
LUM=np.array([.2126,.7152,.0722]); X=np.array([[.4124,.3576,.1805],[.2126,.7152,.0722],[.0193,.1192,.9505]])
H=json.load(open('haze/h1600.json')); k=.9678
def cct(rgb):
    x=X@np.array(rgb); a,b=x[0]/x.sum(),x[1]/x.sum(); n=(a-.3320)/(.1858-b); return round(449*n**3+3525*n*n+6823.3*n+5520.33),round(a,3),round(b,3)
ed,en=np.array(H['edir_rgb'])*k,np.array(H['edn_rgb'])*k
print('16:00 engine W/m2 rgb sun on level',ed.round(1),'sky',en.round(1),'ratio rgb',(en/ed).round(3),'ratio Y',(en@LUM/(ed@LUM)).round(3),'lux sun,sky',683*ed@LUM,683*en@LUM,'EV100 incident',math.log2(683*(ed+en)@LUM/2.5))
print('xy/CCT sun',cct(ed),'sky',cct(en),'all',cct(ed+en))
r=np.array(H['rgb'])*k; vz=H['vza_deg']
for z in (0,45,80,89.5):
    i=vz.index(z)
    for a in (0,90,180): print('sky vza',z,'raz',a,'cd/m2',round(683*r[i,a//10]@LUM),'cct',cct(r[i,a//10]))
Es=ed/math.sin(math.radians(53.6))
for t in H['targets']:
    T=np.array(t['transmittance_rgb']);Lp=np.array(t['inscatter_rgb'])*k;sk=np.array(t['sky_above_rgb'])*k
    # west-facing 35 deg slope facing the sun azimuth: cos = cos(53.6 zenith...) 
    c=math.cos(math.radians(90-53.6-35)); E1=Es*c+en*.85; E0=en*.7
    f=lambda rho,E:Lp+T*np.array(rho)*E/math.pi
    rock,veg,sh=f([.26,.24,.21],E1),f([.045,.065,.035],E1),f([.26,.24,.21],E0)
    g=lambda a:round(float(a@LUM/(sk@LUM)),2)
    print(t['name'],t['distance_km'],'T',T.round(2),'path/sky',(Lp/sk).round(2),'rock,veg,shaded rock over sky',g(rock),g(veg),g(sh),'rock/veg',round(float(rock@LUM/(veg@LUM)),2),'rock/shade',round(float(rock@LUM/(sh@LUM)),2),'veg xy',cct(veg)[1:],'rock xy',cct(rock)[1:])
# vv009 at more haze: what the engine picture would show
import subprocess
v='vv009';K=dict(np.load(f'pk_{v}.npz'));L=np.load(f'li_{v}.npz');M=L['M'];d=K['d']/1000;sel=67.54
def rd(f):
    H=json.load(open(f));T=H['targets'];km=[t['distance_km'] for t in T];g=lambda k:np.stack([np.interp(d,km,[t[k][c] for t in T]) for c in range(3)],-1)
    ed=np.array(H['edir_rgb']);en=np.array(H['edn_rgb']);E=ed/math.sin(math.radians(sel))*(L['vis']*L['cos'])[...,None]+en*L['svf'][...,None]
    return g('transmittance_rgb'),g('inscatter_rgb'),E,np.mean([t['sky_above_rgb'] for t in T],0)
R0=rd('haze/vv009.json')
rho=np.load('rho_vv009_dorf.npz')
def st(x): return np.log(np.clip(x[M]@LUM,1e-3,None)).std()
for a in (.075,.11,.15):
    q=rd(f'haze/vv009_{a}.json'); T,Lp,E,sk=q; e=Lp+T*np.clip(rho['engine'],0,None)*E/math.pi; p=np.clip(rho['photo'],0,None)
    print('vv009 aod',a,'engine picture std lnY',st(e).round(3),'mountain/sky rgb',(np.median(e[M],0)/sk).round(2),'T',np.median(T[M],0).round(2))
ph=K['photo'].astype(float)
s=np.where(ph<=.0031308,12.92*ph,1.055*np.clip(ph,1e-9,None)**(1/2.4)-.055);n,kk=1.0976,.2343;a=np.clip(s/(1+kk**n),1e-6,1-1e-6);x=kk*(a/(1-a))**(1/n)
from scipy import ndimage
B=ndimage.binary_dilation(M,structure=np.ones((31,1)))&~M&(K['sky']>.95)&(K['wires']<.05)&~np.isfinite(d)
print('vv009 photo std lnY',st(x).round(3),'mountain/sky rgb',(np.median(x[M],0)/np.median(x[B],0)).round(2))
