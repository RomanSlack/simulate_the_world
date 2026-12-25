import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from rgl import *
from scipy.ndimage import maximum_filter
from PIL import ImageDraw as ID
h=np.array(tile('44')[4:10004,4:10004:1],'f4');h[h<-500]=np.nan
n=625;m=np.nanmean(h.reshape(n,16,n,16),axis=(1,3)) if np.isfinite(h).all() else h.reshape(n,16,n,16).mean((1,3))
gy,gx=np.gradient(m,16);s=np.hypot(gx,gy);ok=np.isfinite(s)
steep=np.where(ok&(s>.84),m,-1e4);yy,xx=np.mgrid[-31:32,-31:32]
top=maximum_filter(np.where(ok,steep,-1e4),footprint=xx**2+yy**2<=31**2);cl=top-m
e0,n0=439998.,4500002.
im=Image.new('1',(n,n));d=ID.Draw(im);k=0
for o in O.values():
    p=[((x-e0)/16,(n0-y)/16) for x,y in o['poly']]
    if all(-5<a<n+5 and -5<b<n+5 for a,b in p): d.polygon(p,fill=1);k+=1
M=np.array(im)&ok
hi=ok&(m>2550);print('polygons in tile',k,'covered km2 %.1f above 2550 m %.1f in polygons %.3f'%(ok.sum()*.000256,hi.sum()*.000256,M.sum()*.000256))
for nm,v,q in(('elev',m,1),('slope',s,1),('cliff',cl,1)): print(nm,np.quantile(v[M],[.05,.25,.5,.75,.95]).round(2))
north=gy/(s+1e-6)   # rows run south: rising to the south means facing north
print('northness',np.quantile(north[M],[.05,.25,.5,.75,.95]).round(2))
f=lambda a,b,x:np.clip((x-a)/(b-a),0,1)**2*(3-2*np.clip((x-a)/(b-a),0,1))
W=f(2550,2850,m)*f(30,90,cl)*f(.08,.18,s)*(1-f(.62,.8,s))*(.45+.55*f(-.7,-.1,north));W[~ok]=0
print('fits: area km2 %.2f; of it in polygons %.3f; mean fits in polygons %.2f'%((W>.5).sum()*.000256,(M&(W>.5)).sum()/(W>.5).sum(),W[M].mean()))
