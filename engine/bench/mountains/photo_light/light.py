# DEM light per photo pixel (every 4th), then photo/engine tables. Runs on the pod: v/bin/python light.py VIEW
import sys,json,math,numpy as np
from scipy import ndimage
import rasterio
from rasterio.windows import from_bounds
from pyproj import Transformer,Proj
v=sys.argv[1]; V=json.load(open('views.json'))[v]; P=V['pose']; H16=json.load(open(f'haze/{v}.json')); G=json.load(open('geom.json'))[v]
K=dict(np.load(f'pk_{v}.npz')); d=K['d'].astype(np.float64); h,w=d.shape; H,W=V['size'][1],V['size'][0]
if 'e' not in P:
    P['e'],P['n']=Transformer.from_crs('EPSG:4326','EPSG:26912',always_xy=True).transform(P['lon'],P['lat'])
    P['heading_grid']=P['heading_true']-Proj('EPSG:26912').get_factors(P['lon'],P['lat']).meridian_convergence
    P['focal_px']=(H/2)/math.tan(math.radians(P['fov_v_deg']/2))
conv=P['heading_true']-P['heading_grid']
c,r=np.meshgrid(np.arange(w)*4+2,np.arange(h)*4+2)
def rays(cols,rows,W,H,f,hd,pt,rl):
    x=cols-W/2;y=H/2-rows;cr,sr=math.cos(math.radians(rl)),math.sin(math.radians(rl));x,y=cr*x-sr*y,sr*x+cr*y
    p=math.radians(pt);fwd=math.cos(p)*f-math.sin(p)*y;up=math.sin(p)*f+math.cos(p)*y
    return hd+np.degrees(np.arctan2(x,fwd)),np.degrees(np.arctan2(up,np.hypot(x,fwd)))
az,el=rays(c,r,W,H,P['focal_px'],P['heading_grid'],P['pitch'],P['roll'])
M=(K['region']>.95)&(K['wires']<.05)&np.isfinite(d)
M&=~ndimage.binary_dilation(~np.isfinite(d),iterations=2)
E=P['e']+d*np.sin(np.radians(az));N=P['n']+d*np.cos(np.radians(az))
b=9000
ds=rasterio.open('/workspace/stw/derived/terrain/t18/truth_dem_5m.tif')
wn=from_bounds(np.nanmin(E[M])-b,np.nanmin(N[M])-b,np.nanmax(E[M])+b,np.nanmax(N[M])+b,ds.transform).round_offsets().round_lengths()
Z=ds.read(1,window=wn,boundless=True,fill_value=np.nan).astype(np.float32); tr=ds.window_transform(wn)
Z=np.where(np.isfinite(Z),Z,1300.)
gy,gx=np.gradient(Z,5.0)
def smp(a,e,n): return ndimage.map_coordinates(a,[(tr.f-n)/5-.5,(e-tr.c)/5-.5],order=1,mode='nearest')
e,n=E[M],N[M]; z0=smp(Z,e,n)
nx,ny=-smp(gx,e,n),smp(gy,e,n); q=np.sqrt(nx*nx+ny*ny+1); nv=np.stack([nx/q,ny/q,1/q],1)
sel,saz=G['el'],G['az']-conv
s=np.array([math.cos(math.radians(sel))*math.sin(math.radians(saz)),math.cos(math.radians(sel))*math.cos(math.radians(saz)),math.sin(math.radians(sel))])
def hor(azd,rmax):
    hz=np.full(e.shape,-1.);t=8.;sa,ca=math.sin(math.radians(azd)),math.cos(math.radians(azd))
    while t<rmax:
        hz=np.maximum(hz,(smp(Z,e+t*sa,n+t*ca)-z0-.5-t*t/2/6.371e6)/t); t+=max(4.,t*.03)
    return np.degrees(np.arctan(hz))
hs=hor(saz,9000); vis=np.clip((sel+.27-hs)/.54,0,1)
cos=np.clip(nv@s,0,None)
# sky factor: cosine-weighted, isotropic, 16 azimuths, horizon by DEM and by the slope itself
svf=np.zeros(e.shape);na=16
for k in range(na):
    a=(k+.5)*360/na; hh=np.radians(np.clip(hor(a,4000),0,89))
    # irradiance on tilted normal from sky above hh in this azimuth sector
    th=np.linspace(0,np.pi/2,31); tm=(th[1:]+th[:-1])/2; dt=th[1]-th[0]
    ch=nv[:,0]*math.sin(math.radians(a))+nv[:,1]*math.cos(math.radians(a))
    for t in tm: svf+=np.where(t>hh,np.clip(ch*np.cos(t)+nv[:,2]*np.sin(t),0,None)*np.cos(t)*dt*2*np.pi/na/np.pi,0)
edir,edn=np.array(H16['edir_rgb'])/math.sin(math.radians(sel)),np.array(H16['edn_rgb'])
# view to surface phase angle: 0 = sun exactly behind the camera
vv=np.stack([np.sin(np.radians(az[M]))*np.cos(np.radians(el[M])),np.cos(np.radians(az[M]))*np.cos(np.radians(el[M])),np.sin(np.radians(el[M]))],1)
phase=np.degrees(np.arccos(np.clip(-(vv@s)*1.0,-1,1)))
o={k:np.zeros(d.shape,np.float32) for k in('cos','vis','svf','phase')}
o['cos'][M]=cos;o['vis'][M]=vis;o['svf'][M]=svf;o['phase'][M]=phase;o['M']=M
np.savez_compressed(f'li_{v}.npz',**o)
print(v,'edir n',edir.round(1),'edn',edn.round(1),'shade share',(vis*cos<.05).mean().round(3),'svf',np.percentile(svf,[5,50,95]).round(2),'phase',np.percentile(phase,[5,50,95]).round(1),'cos sunlit',np.percentile(cos[vis>.9],[5,50,95]).round(2))
