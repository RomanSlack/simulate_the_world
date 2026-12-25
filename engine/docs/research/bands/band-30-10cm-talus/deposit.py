# CPU copy of origin/swarm/boulders-b2 deposit.slang lines 76-126 and loose.slang (flat metric, 33 deg slope)
import numpy as np
np.seterr(over='ignore'); U=np.uint32; SM=.018; G=0x9e3779b9; MU=.00233
def hsh(x):
    x=x.astype(U) if hasattr(x,'astype') else U(x)
    x=x^(x>>U(16)); x=x*U(0x7feb352d); x=x^(x>>U(15)); x=x*U(0x846ca68b); return x^(x>>U(16))
unit=lambda h:hsh(h).astype(float)/4294967296.
rot=lambda x,k:(x<<U(k))|(x>>U(32-k))
key3=lambda a,b,c:hsh(hsh(a)^rot(hsh(b),13)^rot(hsh(c),7)^U(0x51a7e5e5))
add=lambda s,n:s+U((n*G)&0xffffffff)
ss=lambda a,b,x:(lambda t:t*t*(3-2*t))(np.clip((x-a)/(b-a),0,1))
def vn(k,sh,salt):
    c=(k>>sh); f=(k&((1<<sh)-1))/float(1<<sh); f=f*f*(3-2*f); s=np.full(len(k),salt^1,U)
    v=lambda a,b:unit(key3((c[:,0]+a).astype(U),(c[:,1]+b).astype(U),s))
    return (v(0,0)*(1-f[:,0])+v(1,0)*f[:,0])*(1-f[:,1])+(v(0,1)*(1-f[:,0])+v(1,1)*f[:,0])*f[:,1]
def patchy(k,cover):
    m=.12+.62*(.6*vn(k,13,0x77)+.4*vn(k,11,0x78)); return ss(m-.16,m+.16,cover)
def occ(k,co): x=4+2*co-k; return min(.13*1.7**x,.92)*ss(-.9,.3,x)
own=lambda r:.46/(1+1.6*r)
def slots(ci,k,p):
    seed=key3(ci[:,0].astype(U),ci[:,1].astype(U),np.full(len(ci),k|(1<<5),U)); on=unit(seed^U(0x11))<p
    at=(ci+.08+.84*np.stack([unit(seed^U(0x22)),unit(seed^U(0x33))],-1))*float(1<<(4+k))
    d=SM*2**k*2**(unit(seed^U(0x44))**1.35); return seed,on,at,d
def stones(T,k,key,cov,co,w,fall,sun,rise,solid):
    sh=4+k; cell=key.astype(np.int64)>>sh; p=cov*occ(k,co); T['w']=np.maximum(T['w'],w*np.clip(p*4,0,1))
    for c in range(9):
        ci=cell+np.array([c%3-1,c//3-1]); seed,on,at,d=slots(ci,k,p)
        if solid: # talus.rs build(): of two in one place the lower seed gives way
            for q in range(9):
                if q==4: continue
                s2,o2,a2,d2=slots(ci+np.array([q%3-1,q//3-1]),k,p)
                on=on&~(o2&(s2>seed)&(np.hypot(*((a2-at).T))*MU<.45*(d+d2)))
        r=(at-key)*MU; b=.5*d; a=b/(.5+.42*unit(add(seed,3)))
        hz=b*(.36+.6*unit(add(seed,4))*np.sqrt(unit(add(seed,2))))*1.5*w
        tr=np.where(unit(add(seed,6))<.6,.9*(unit(add(seed,7))-.5)+np.where(unit(add(seed,8))<.5,0,1.5708),6.2832*unit(add(seed,7)))
        x0=fall*np.cos(tr)[:,None]+np.array([-fall[1],fall[0]])*np.sin(tr)[:,None]; y0=np.stack([-x0[:,1],x0[:,0]],-1)
        q=-np.stack([(r*x0).sum(1)/a,(r*y0).sum(1)/b],-1)
        nn=lambda x,y:np.stack([x,y],-1)/np.hypot(x,y)[:,None]
        c1=nn(np.ones(len(a)),.55+unit(add(seed,21))); c2=nn(-np.ones(len(a)),.4+1.2*unit(add(seed,22)))
        e=np.stack([abs(q[:,0])/.92,abs(q[:,1])/.9,abs((q*c1).sum(1))/.92,abs((q*c2).sum(1))/.9],-1); ed=e.max(1); w_=e.argmax(1)
        ln=.55*(np.stack([unit(add(seed,23)),unit(add(seed,24))],-1)-.5); h=hz*(1+.6*(ln*q).sum(1))
        hit=on&(ed<1)&(h>T['h'])
        outs=np.stack([x0*np.sign(q[:,:1]),y0*np.sign(q[:,1:]),(x0*c1[:,:1]+y0*c1[:,1:])*np.sign((q*c1).sum(1))[:,None],(x0*c2[:,:1]+y0*c2[:,1:])*np.sign((q*c2).sum(1))[:,None]],1)[np.arange(len(a)),w_]
        fl=ss(.7,.8,ed)[:,None]; tl=w*((-ln[:,:1]*x0-ln[:,1:]*y0)*(1-fl)+1.15*outs*fl)
        T['h']=np.where(hit,h,T['h']); T['tilt']=np.where(hit[:,None],tl,T['tilt']); T['k']=np.where(hit,k,T['k'])
        ts=(r*sun).sum(1); ms=((r-ts[:,None]*sun)**2).sum(1); rad=a*.4+b*.6; ch=1-ms/rad**2
        T['sh']=np.where(on&(ch>0)&(ts>0),np.maximum(T['sh'],hz-np.maximum(ts-rad*np.sqrt(np.maximum(ch,0)),0)*rise),T['sh'])
rng=np.random.default_rng(37); N=6000
sl=np.radians(33); fall=np.array([1.,0]); n=np.array([np.sin(sl),0,np.cos(sl)])
def run(fp,cover,co,az,el,solid=False,cls=None):
    key=np.uint32(2**31)+rng.integers(0,1<<16,(N,2)); key=key.astype(np.int64)
    s=np.array([np.cos(np.radians(el))*np.cos(np.radians(az)),np.cos(np.radians(el))*np.sin(np.radians(az)),np.sin(np.radians(el))])
    sn=s@n; st=s-sn*n; sh=st[:2]; q=max(np.hypot(*sh),1e-3); sh=sh/q; rise=max(sn,0)/q
    c=patchy(key,cover); T=dict(h=np.zeros(N),sh=np.full(N,-1e3),tilt=np.zeros((N,2)),w=np.zeros(N),k=np.full(N,-1))
    kb=int(np.clip(np.floor(np.log2(fp/SM)),0,8))
    for k in ([cls] if cls is not None else [kb+3,kb+2,kb+1,kb]):
        r=SM*2**k/fp; w=ss(.8,1.7,r)*(1-ss(6,9,r)) if cls is None else 1.
        if k<=8 and w>0: stones(T,k,key,c,co,float(w),fall,sh,rise,solid)
    if cls is not None: return (T['h']>0).mean()
    sd=hsh((key[:,0]>>9).astype(U)^hsh((key[:,1]>>9).astype(U)+U(G))); sd=hsh(sd+U(G))
    keep=.5+.3*(rng.random(N)-.5); vis=~((c<keep)&(T['h']<=0))
    dark=np.maximum(own(rise)*(1-.75*T['w']),.92*ss(0,max(fp,.01),T['sh']-T['h'])); dark=np.maximum(dark,np.where(T['h']<=0,.45*T['w'],0))
    m=n+np.concatenate([T['tilt'],np.zeros((N,1))],1); m/=np.linalg.norm(m,axis=1)[:,None]
    E=lambda m,d:(1-.38*d)*(np.maximum(m@s,0)*(1-d)+.18*(.6+.4*m[...,2])); lit=E(m,dark)
    return vis.mean(),(T['h']>0).mean(),dark[vis].mean(),(lit[vis].mean() if vis.any() else np.nan)/E(n,0.),T['w'].mean(),c.mean()
if __name__=="__main__":
    print("dist m | pixel is deposit, stone seen, mean dark, light vs smooth ground, top.w, true cover c")
    for cover,co in((.95,.2),(.95,.8),(.45,.3)):
        for az,el in((40,40),):
            for D in(20,40,80,160,320,640,1000,1500,2500,4000):
                print(cover,co,D,np.round(run(D*.00097/.6,cover,co,az,el),3))
    print("cover of class k alone on full cover: deposit, solids after collisions")
    for co in(.2,.8): print(co,[(k,round(float(run(1,1.2,co,40,40,False,k)),3),round(float(run(1,1.2,co,40,40,True,k)),3)) for k in range(0,7)])
    # merged/boulders/b2: stones laid on the level-25 ground, drawn on level 26 to 29 ground
    print("ground left out of settle(): stone top over drawn ground; share fully under, share with >half of its shown height gone, share floating")
    M=200000
    for k in range(0,5):
        d=SM*2**k*2**(rng.random(M)**1.35); b=d/2; h=2*b*(.9-.52*rng.random(M)-.12*rng.random(M))*.95; bury=.10+.32*rng.random(M)
        lam=[MU*2**w for w in(7,6,5,4)]; amp=np.array([.93*.047*(l/1.41)**1.07 for l in lam])
        dist=.7*SM*2**k*1.4/(2.5*.00097); cell=dist*4*.00097; nl=min(4,max(0,1+int(np.floor(np.log2(.30/cell)))))
        lv=min(29,25+max(0,int(np.ceil(np.log2(.298/cell))))); a=amp[:lv-25]; a=a*np.array([min(1,(l/2)/dm) for l,dm in zip(lam,[np.median(2*b)]*4)])[:lv-25]
        sg=float(np.sqrt((a**2).sum())); e=sg*rng.standard_normal(M); top=(1-bury)*h
        print("class",k,"%.0f-%.0f mm"%(SM*2**k*1e3,SM*2**k*2e3),"at %.0f m drawn level %d, missing relief rms %.1f mm, mean shown height %.1f mm"%(dist,lv,sg*1e3,top.mean()*1e3),"under %.1f%% half gone %.1f%% floating %.1f%%"%(100*(e>top).mean(),100*(e>top/2).mean(),100*(-e>bury*h).mean()))
