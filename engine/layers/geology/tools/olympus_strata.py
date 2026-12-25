"""Does one bed plane predict the mapped rock of Mount Olympus? (docs/research/rocks/big-cottonwood.md)

Height along the bed normal from the summit ground, on 3DEP 10 m heights, against the UGS M-285DM polygons.
  mkdir gis; curl -G https://webmaps.geology.utah.gov/arcgis/rest/services/GeolMap/7_5_Quads/MapServer/3177/query \\
    --data-urlencode "where=1=1" -d "outFields=*&f=json&outSR=26912" -o gis/u3177.json
  python olympus_strata.py gis
"""
import json,math,sys,numpy as np,rasterio
from rasterio.features import rasterize
from rasterio.warp import reproject,Resampling
from pyproj import Transformer
D=sys.argv[1]
x0,y0=Transformer.from_crs(4326,26912,always_xy=True).transform(-111.7712,40.6566);print('anchor',x0,y0)
X0,X1,Y0,Y1,C=432400,436600,4497000,4502400,10
H,W=(Y1-Y0)//C,(X1-X0)//C;T=rasterio.transform.from_origin(X0,Y1,C,C)
z=np.full((H,W),np.nan,np.float32)
with rasterio.open("/data/stw/raw/ecology/3dep13/USGS_13_n41w112.tif") as d:
    w=rasterio.windows.from_bounds(-111.82,40.61,-111.73,40.69,d.transform);a=d.read(1,window=w)
    reproject(a,z,src_transform=d.window_transform(w),src_crs=d.crs,dst_transform=T,dst_crs="EPSG:26912",resampling=Resampling.bilinear)
names={'Zbcq':1,'Zbcs':2,'Zm':3,'Ct':4,'Zmcg':3}
allu=set();sh=[]
for f in json.load(open(f"{D}/u3177.json"))['features']:
    s=f['attributes']['UnitSymbol'];allu.add(s);k=names.get(s,9 if not s.startswith('Q') else 5);sh.append(({'type':'Polygon','coordinates':f['geometry']['rings']},k))
print(sorted(allu))
u=rasterize(sh,out_shape=(H,W),transform=T,fill=0,dtype=np.uint8)
yy,xx=np.mgrid[0:H,0:W];E=X0+(xx+.5)*C-x0;N=Y1-(yy+.5)*C-y0
za=z[int((Y1-y0)/C),int((x0-X0)/C)];print('z anchor',za)
for az,dp in((345.5,49.6),(340.1,52.7),(338,48.4)):
    a,q=math.radians(az),math.radians(dp)
    s=math.sin(q)*(math.sin(a)*E+math.cos(a)*N)+math.cos(q)*(z-za)
    al=math.cos(a)*E-math.sin(a)*N   # along strike
    for half in(400,800,1500):
        m=(abs(al)<half)&np.isfinite(z)&((u==1)|(u==2)|(u==3)|(u==4))
        b=np.floor(s/10).astype(int);tot=ag=0;seq=[]
        for k in range(-160,60):
            v=u[m&(b==k)]
            if len(v)<8: seq.append((k,0,0));continue
            c=np.bincount(v,minlength=5);tot+=len(v);ag+=c.max();seq.append((k,int(c.argmax()),round(c.max()/len(v),2)))
        # base rate
        c=np.bincount(u[m&(s>-1600)&(s<600)],minlength=5)
        runs=[];
        for k,r,p in seq:
            if runs and runs[-1][2]==r: runs[-1][1]=(k+1)*10
            else: runs.append([k*10,(k+1)*10,r])
        zb=m&(u<3)&(s>-1600)
        print(az,dp,'half',half,'agree',round(ag/tot,3),'majority base',round(c.max()/c.sum(),3)); 
        if half<1500: print('   ',[(r[0],r[1],'.QSMT'[r[2]]) for r in runs])

# the table in src/forms/big_cottonwood.rs, scored alone
a,q=math.radians(340.1),math.radians(52.7)
s=math.sin(q)*(math.sin(a)*E+math.cos(a)*N)+math.cos(q)*(z-za);al=math.cos(a)*E-math.sin(a)*N
tab=[(600,4),(280,3),(30,1),(-230,2),(-310,1),(-460,2),(-490,1),(-1250,2),(-1350,1),(-1500,2),(-1580,1)]
p=np.zeros_like(u)
for t,r in tab: p[s<t]=r
for half in(400,800,1500):
    m=(abs(al)<half)&np.isfinite(z)&(u>0)&(u<5)&(s<600)&(s>-1600)
    arg=m&(u==2)
    print('table, half width',half,'cells',m.sum(),'agree',round(float((p==u)[m].mean()),3),'argillite found',round(float((p==2)[arg].mean()),3),'argillite named rightly',round(float((u==2)[m&(p==2)].mean()),3))
