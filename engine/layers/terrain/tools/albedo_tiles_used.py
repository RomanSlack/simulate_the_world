# which atlas tiles can be sampled from a camera, looking in every direction (terrain select.rs rule, 4 px per vertex cell)
# usage: albedo_tiles_used.py ALBEDO_SET (a folder with A06.pages to A18.pages)
import numpy as np, struct, math, sys
R=6.371e6; EDGE=R*math.pi/2; PPR=1080/(2*math.tan(math.radians(22.5)))
def quad(s): return np.where(s>=.5,(4*s*s-1)/3,(1-4*(1-s)**2)/3)
def xyz(f,u,v):
    o=np.ones_like(u); T=[(o,u,v),(-u,o,v),(-u,-v,o),(-o,-v,-u),(v,-o,-u),(v,u,-o)]
    r=np.zeros((len(f),3))
    for k in range(6):
        m=f==k; r[m]=np.stack(T[k],-1)[m]
    return r/np.linalg.norm(r,axis=1,keepdims=True)
L={}
for l in range(6,19):
    b=open(f'{sys.argv[1]}/A{l:02}.pages','rb').read(20+12*4000); n=struct.unpack('<I',b[12:16])[0]
    k=np.frombuffer(b[20:20+12*n],'<u4').reshape(-1,3).astype(np.int64); s=1/2**(l-6)
    c=xyz(k[:,0],quad((k[:,1]+.5)*s),quad((k[:,2]+.5)*s)); q=xyz(k[:,0],quad(k[:,1]*s),quad(k[:,2]*s))
    L[l]=(k,c,np.linalg.norm(c-q,axis=1)*R)
kids={}
for l in range(6,19):
    have=set(map(tuple,L[l+1][0])) if l<18 else set()
    kids[l]=np.array([sum((f,2*i+a,2*j+b) in have for a in(0,1) for b in(0,1)) for f,i,j in L[l][0]])
def V(d): return np.clip(np.ceil(np.log2(EDGE*PPR/(4*np.maximum(d,1.)))),6,29)
def used(lat,lon,h):
    la,lo=np.radians([lat,lon]); e=np.array([np.cos(la)*np.cos(lo),np.cos(la)*np.sin(lo),np.sin(la)])*(R+h); out={}
    hor=math.sqrt(2*R*h+h*h)+2.3e5
    for l,(k,c,rad) in L.items():
        d=np.linalg.norm(c*R-e,axis=1); lo_,hi=np.maximum(d-rad,h),np.minimum(d+rad,hor)
        out[l]=int(((lo_<=hor)&(V(lo_)+2>=l)&((V(np.maximum(hi,lo_))+1<=l)|(kids[l]<4))).sum())
    return out
print('height km | tiles in reach, all directions | per level 6..18')
for h in (20000,7548,1438,400,148,31,10,1.7,.088):
    u=used(40.65,-111.7,h*1e3); print(h,sum(u.values()),*u.values())
rng=np.random.default_rng(1); z=rng.uniform(-1,1,300); lo=rng.uniform(-180,180,300)
for h in (400,30,3):
    t=[sum(used(math.degrees(math.asin(a)),b,h*1e3).values()) for a,b in zip(z,lo)]; print('300 places on the globe at',h,'km: median',int(np.median(t)),'most',max(t))
t=[sum(used(la,lo,h*1e3).values()) for h in (400,100,30,10,3) for la in np.arange(36,46,1) for lo in np.arange(-117,-105,1)]; print('120 places in and around Utah at 3 to 400 km: median',int(np.median(t)),'most',max(t))
