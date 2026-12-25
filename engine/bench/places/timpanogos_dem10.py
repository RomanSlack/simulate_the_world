"""Run on a pod from a scratch folder, needs numpy, scipy, rasterio. Private test page set: v4 with the USGS 1/3 arc-second model (10 m) laid over the 30 m one around Mount Timpanogos.
Its L20 holds only this place (no Olympus lidar), so it is for STW_TERRAIN_PAGES in tests, never a default.
L19 as an overlay, L20 (9.6 m cells) as a small file of its own. Heights are shifted to v4's datum by the median difference."""
import sys,os,json,struct,numpy as np,rasterio
from rasterio.windows import from_bounds
from scipy import ndimage
sys.path.insert(0,'/root/wt/place-timpanogos'); from pipeline.geo import latlon_to_cell,cell_point_normal,normal_to_latlon
SRC=os.path.realpath('/workspace/stw/derived/terrain/v4'); OUT='/root/scratch/place-timpanogos/terrain10'; os.makedirs(OUT,exist_ok=True)
BOX=(40.350,40.440,-111.700,-111.585)
f='dem13.npz'
if not os.path.exists(f):
    with rasterio.open('/vsicurl/https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/n41w112/USGS_13_n41w112.tif') as r:
        w=from_bounds(BOX[2]-.01,BOX[0]-.01,BOX[3]+.01,BOX[1]+.01,r.transform).round_offsets().round_lengths()
        np.savez(f,h=r.read(1,window=w),t=np.array(r.window_transform(w))[:6]); print(r.tags())
d=np.load(f); H=d['h'].astype('f8'); T=d['t']; print('dem',H.shape,H.min(),H.max())
def dem(la,lo): return ndimage.map_coordinates(H,[(la-T[5])/T[4]-.5,(lo-T[2])/T[0]-.5],order=1,mode='nearest')
def ll(l,i,j): return normal_to_latlon(*cell_point_normal(4,l,i,j))
def base19(keys):
    out={}
    with open(SRC+'/L19.pages','rb') as fh:
        m,l,n,s=struct.unpack('<8s3i',fh.read(20)); a=np.frombuffer(fh.read(28*n),dtype=[('k','<i4',3),('f','<f4',4)])
        ix={tuple(k):q for q,k in enumerate(a['k'].tolist())}
        for k in keys:
            q=ix[k]; fh.seek(20+28*n+q*9248); out[k]=a['f'][q,0]+a['f'][q,1]*np.frombuffer(fh.read(9248),'<u2').reshape(68,68).astype('f8')
    return out
c=[latlon_to_cell(la,lo,19) for la in BOX[:2] for lo in BOX[2:]]
I=[int(x[1])>>6 for x in c]; J=[int(x[2])>>6 for x in c]
keys=[(4,p,q) for p in range(min(I)+1,max(I)) for q in range(min(J)+1,max(J))]
B=base19(keys); i0,j0=min(k[1] for k in keys)*64,min(k[2] for k in keys)*64; ni,nj=max(k[1] for k in keys)*64+64-i0,max(k[2] for k in keys)*64+64-j0
b=np.zeros((nj+4,ni+4))
for k,v in B.items(): b[k[2]*64-j0:k[2]*64-j0+68,k[1]*64-i0:k[1]*64-i0+68]=v
jj,ii=np.mgrid[-2:nj+2,-2:ni+2]
h=dem(*ll(19,ii+i0,jj+j0)); off=np.median(b-h); print('pages',len(keys),'offset',off,'rms after',np.std(b-h),'p99',np.percentile(abs(b-h-off),99))
def fade(jj,ii,s): 
    e=np.minimum(np.minimum(ii,ni*s-1-ii),np.minimum(jj,nj*s-1-jj))/(24.*s); e=np.clip(e,0,1); return e*e*(3-2*e)
n19=b+(h+off-b)*fade(jj,ii,1)
def write(name,l,items):
    hd=b'STWTPG01'+struct.pack('<III',l,len(items),68); D=b'';P=b''
    for k,s in items:
        lo,hi=float(s.min()),float(s.max()); sc=max(hi-lo,1e-3)/65534; m=s[2:-2,2:-2]
        D+=struct.pack('<IIIffff',*k,lo,sc,float(m.min()),float(m.max())); P+=np.clip(np.rint((s-lo)/sc),0,65534).astype('<u2').tobytes()
    open(f'{OUT}/{name}','wb').write(hd+D+P); return dict(level=l,file=name,pages=len(items),quant_err_max_m=0.01,bytes=len(hd+D+P))
write('timp19.pages',19,[(k,n19[k[2]*64-j0:k[2]*64-j0+68,k[1]*64-i0:k[1]*64-i0+68]) for k in keys])
jj,ii=np.mgrid[-2:nj*2+2,-2:ni*2+2]
up=ndimage.map_coordinates(b,[(jj+.5)/2-.5+2,(ii+.5)/2-.5+2],order=1,mode='nearest')
n20=up+(dem(*ll(20,ii+i0*2,jj+j0*2))+off-up)*fade(jj,ii,2)
row20=write('L20.pages',20,[((4,p,q),n20[q*64-2*j0:q*64-2*j0+68,p*64-2*i0:p*64-2*i0+68]) for p in range(i0//32,(i0+ni)//32) for q in range(j0//32,(j0+nj)//32)])
ix=json.load(open(SRC+'/index.json')); L=[]
for r in ix['levels']:
    if r['level']>19: continue
    r=dict(r); p=f"{OUT}/{r['file']}"
    if not os.path.lexists(p): os.symlink(f"{SRC}/{r['file']}",p)
    if r['level']==19: r['overlay']='timp19.pages'
    L.append(r)
ix['levels']=L+[row20]; json.dump(ix,open(OUT+'/index.json','w'),indent=1)
for x in ('checkpoints.bin',):
    if not os.path.lexists(f'{OUT}/{x}'): os.symlink(f'{SRC}/{x}',f'{OUT}/{x}')
print(os.listdir(OUT))
