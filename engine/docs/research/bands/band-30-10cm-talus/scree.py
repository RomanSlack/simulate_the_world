# CPU copy of origin/swarm/boulders terrain-micro/shaders/scree.slang (lines 25-151), numpy
import numpy as np
np.seterr(over='ignore'); U=np.uint32
def pcg3(v):
    v=[(a*U(1664525)+U(1013904223)) for a in v]
    def mix(v):
        x=v[0]+v[1]*v[2]; y=v[1]+v[2]*x; z=v[2]+x*y; return [x,y,z]
    v=mix(v); v=[a^(a>>U(16)) for a in v]; return mix(v)
u3=lambda h:np.stack([(a>>U(8)).astype(np.float64)/16777216. for a in h],-1)
def stone_at(q,w):
    c=(q-((1<<w)>>1)).astype(np.int64)&0xffffffff
    cell=c>>w; f=(c&((1<<w)-1))/float(1<<w) if w<30 else 0
    f=f+0.5/float(1<<w); mask=0xffffffff>>w; n=len(q)
    a=np.full(n,100.);b=np.full(n,100.);h=[np.zeros(n,U)]*3
    for k in range(8):
        o=np.array([k&1,k>>1&1,k>>2])
        e=((cell+o)&mask).astype(U); s=np.array([0x7f4a7c15,0x1b873593,0x85ebca6b],np.uint64)
        g=pcg3([e[:,i]^U((int(s[i])+w)&0xffffffff) for i in range(3)])
        r=f-o-.8*(u3(g)-.5); d=(r*r).sum(1); first=d<a
        b=np.where(first,a,np.minimum(b,d)); h=[np.where(first,g[i],h[i]) for i in range(3)]; a=np.where(first,d,a)
    return h,np.sqrt(b)-np.sqrt(a)
ss=lambda a,b,x:(lambda t:t*t*(3-2*t))(np.clip((x-a)/(b-a),0,1))
nz=lambda v:v/np.linalg.norm(v,axis=-1,keepdims=True)
lat,lon=np.radians(40.6),np.radians(-111.7)
UP=np.array([np.cos(lat)*np.cos(lon),np.cos(lat)*np.sin(lon),np.sin(lat)]); EA=np.array([-np.sin(lon),np.cos(lon),0]); NO=np.cross(UP,EA)
dirv=lambda az,el:np.cos(np.radians(el))*(np.sin(np.radians(az))*EA+np.cos(np.radians(az))*NO)+np.sin(np.radians(el))*UP
rng=np.random.default_rng(37)
def scree(n,fp,c,N=60000,extent=400.):
    t1=nz(np.cross(n,[.3,.5,.81])); t2=np.cross(n,t1)
    P=((rng.random((N,1))-.5)*t1+(rng.random((N,1))-.5)*t2)*extent*256
    base0=(np.array([-1.8e6,-4.5e6,4.1e6])*256).astype(np.int64)
    q=base0+np.floor(P).astype(np.int64)
    lod=np.log2(fp*256*1.8); base=np.floor(lod); S=0; tilt=0; tone=1.; info=[]
    for k in(1,2):
        lw=base+k;x=lw-lod; g=np.clip(x,0,1)*np.clip(2-x,0,1)*np.clip(.25*(13-lw),0,1)
        h,edge=stone_at(q,int(np.clip(lw,1,13)))
        r=u3(pcg3([h[i]^U(0x5bd1e995) for i in range(3)]))
        on=(u3(h)[:,0]<=1.15*c)*g
        S=S+on[:,None]*nz(n+1.3*(2*r-1)); tilt=tilt+on
        tone=tone*(1+on*((.72+.56*r[:,0])*(.45+.835*ss(0,.22,edge))-1)); info.append((2**lw/256,round(float(g),2)))
    face=nz(S+1e-4*n); T=.62*np.clip(tilt,0,1); return face,T,tone,info
def light(m,sun,sw,sk): return sw*np.maximum(m@sun,0)+sk*(.6+.4*(m@UP))
if __name__=="__main__":
    n=UP
    for fp in(.05,.2,1.,3.):
        f,T,tone,i=scree(n,fp,.9); print("fp",fp,"cells(m,g)",i,"mean tone %.3f sd %.3f mean tilt %.2f"%(tone.mean(),tone.std(),T.mean()))
    print("\nmean light of covered ground / smooth ground (cover 0.9, fp 0.2 m); 'nocorr' = tone shuffled; 'noclip' = no 2x cap")
    print("slope 33 deg; aspect, sun az, el: drawn nocorr noclip")
    for asp in(0,90,180,270):
        n=nz(np.cos(np.radians(33))*UP+np.sin(np.radians(33))*dirv(asp,0)); f,T,tone,_=scree(n,.2,.9)
        m=nz(n*(1-T[:,None])+f*T[:,None])
        for az,el in((100,20),(140,40),(180,50),(220,40),(260,20)):
            s=dirv(az,el); sw,sk=1.,.18; ln=light(n,s,sw,sk); lm=light(m,s,sw,sk)
            r=.5*tone*lm/max(ln,1e-3); sh=.5*rng.permutation(tone)*lm/ln
            print(asp,az,el,"n.s %.2f"%(n@s),"%.3f %.3f %.3f"%(2*np.minimum(r,1).mean(),2*np.minimum(sh,1).mean(),2*r.mean()),"capped %.0f%%"%(100*(r>1).mean()))
