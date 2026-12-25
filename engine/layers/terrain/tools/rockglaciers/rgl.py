import json,sys,numpy as np,tifffile
from scipy.ndimage import gaussian_filter,map_coordinates
from PIL import Image,ImageDraw
D='/root/l6/lidar/usgs_3dep_1m/'
T={'44':(D+'USGS_1M_12_x44y450_UT_StatewideNCentral_2020_A20.tif',439994.,4500006.),'43':(D+'USGS_1M_12_x43y450_UT_StatewideNCentral_2020_A20.tif',429994.,4500006.)}
O={o['id']:o for o in json.load(open('/root/l6/form-rockglaciers/out/utah.json'))}
_m={}
def tile(k):
    if k not in _m:
        t=tifffile.TiffFile(T[k][0]);p=t.pages[0]
        _m[k]=np.load('/root/l6/form-rockglaciers/out/t%s.npy'%k,mmap_mode='r') if __import__('os').path.exists('/root/l6/form-rockglaciers/out/t%s.npy'%k) else None
        if _m[k] is None:
            h=p.asarray();np.save('/root/l6/form-rockglaciers/out/t%s.npy'%k,h);_m[k]=h
    return _m[k]
def win(E,N,s):
    k='44' if E>=440000 else '43';_,e0,n0=T[k];h=tile(k)
    y=int(round(n0-N))-s//2;x=int(round(E-e0))-s//2
    ox,oy=max(-x,0),max(-y,0);w=np.full((s,s),np.nan)
    a=np.array(h[max(y,0):y+s,max(x,0):x+s],float);a[a<-500]=np.nan;w[oy:oy+a.shape[0],ox:ox+a.shape[1]]=a
    return w
def shade(h,dx=1.,az=315,alt=40):
    gy,gx=np.gradient(h,dx);a,b=np.radians(az),np.radians(alt)
    l=(np.array([np.sin(a)*np.cos(b),np.cos(a)*np.cos(b),np.sin(b)]))
    v=(-gx*l[0]+gy*l[1]+l[2])/np.sqrt(1+gx*gx+gy*gy)
    return (np.nan_to_num(np.clip(v,0,1))*235+15).astype(np.uint8)
