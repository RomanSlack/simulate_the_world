import json,math,glob,sys,os,collections
import numpy as np,tifffile
R,P=json.load(open('out/b.json'))
def utm(lat,lon):
    a=6378137.;f=1/298.257222101;e2=f*(2-f);k0=.9996;ep=e2/(1-e2)
    p=math.radians(lat);l=math.radians(lon+111)
    N=a/math.sqrt(1-e2*math.sin(p)**2);T=math.tan(p)**2;C=ep*math.cos(p)**2;A=l*math.cos(p)
    M=a*((1-e2/4-3*e2**2/64-5*e2**3/256)*p-(3*e2/8+3*e2**2/32+45*e2**3/1024)*math.sin(2*p)+(15*e2**2/256+45*e2**3/1024)*math.sin(4*p)-(35*e2**3/3072)*math.sin(6*p))
    E=k0*N*(A+(1-T+C)*A**3/6+(5-18*T+T*T+72*C-58*ep)*A**5/120)+5e5
    return E,k0*(M+N*math.tan(p)*(A*A/2+(5-T+9*C+4*C*C)*A**4/24+(61-58*T+T*T)*A**6/720))
U=[i for i,r in enumerate(R) if r['STATE']=='Utah']
out=[]
for i in U:
    r=R[i];la,lo=float(r['LAT']),float(r['LONG']);E,N=utm(la,lo)
    q=np.array(P[i]);x=q[:,0];y=q[:,1];x1=np.roll(x,-1);y1=np.roll(y,-1);x0,y0=x[0],y[0]
    c=(x-x0)*(y1-y0)-(x1-x0)*(y-y0);A=c.sum()/2
    cx=((x+x1-2*x0)*c).sum()/6/A+x0;cy=((y+y1-2*y0)*c).sum()/6/A+y0
    n=(math.sin(math.radians(29.5))+math.sin(math.radians(45.5)))/2
    t=n*math.radians(lo+96)-math.radians(lo+111)*math.sin(math.radians(la))
    dx,dy=x-cx,y-cy; ex=dx*math.cos(t)-dy*math.sin(t); ny=dx*math.sin(t)+dy*math.cos(t)
    out.append(dict(id=i,cls=float(r['RG_CLASS']),a=float(r['AREA_KM2'])*100,la=la,lo=lo,el=float(r['ELEV']),sl=float(r['SLOPE']),e=float(r['EAST']),n=float(r['NORTH']),E=E,N=N,poly=np.c_[ex+E,ny+N].tolist()))
json.dump(out,open('out/utah.json','w'))
def rg(o):
    if o['lo']<-111.2 and 40.0<o['la']<41.9: return 'Wasatch'
    if o['lo']>-111.2 and 40.2<o['la']<41.2: return 'Uinta'
    return 'other'
for g in('Wasatch','Uinta','other'):
    s=[o for o in out if rg(o)==g]
    if s: print(g,len(s),'cls',collections.Counter(o['cls'] for o in s),'ha total %.0f med %.1f'%(sum(o['a'] for o in s),np.median([o['a'] for o in s])),'elev q',np.quantile([o['el'] for o in s],[.05,.25,.5,.75,.95]).round(),'slope q',np.quantile([o['sl'] for o in s],[.1,.5,.9]).round(1),'northness>0 %.2f'%np.mean([o['n']>0 for o in s]))
fs=glob.glob('/root/l6/lidar/*/*.tif');box=[]
for f in fs:
    with tifffile.TiffFile(f) as t:
        p=t.pages[0];d=p.tags['ModelPixelScaleTag'].value[0];q=p.tags['ModelTiepointTag'].value
        box.append((f,q[3],q[4],p.shape[1]*d,p.shape[0]*d))
for b in box[:0]+[b for b in box if '3dep' in b[0]]: print(b)
for o in out:
    for f,e,n,w,h in box:
        if e<o['E']<e+w and n-h<o['N']<n: print(o['id'],rg(o),o['cls'],'%.1f ha el %.0f sl %.0f E %.0f N %.0f'%(o['a'],o['el'],o['sl'],o['E'],o['N']),os.path.basename(f), 'test' if (int(o['E']//1000)+int(o['N']//1000))%3==0 else 'fit')
