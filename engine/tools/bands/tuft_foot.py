# Mean thatch, sky and sun that tuft_foot() (grass.slang) gives per grass profile, against its far constant,
# and the tufts that never reach its map. A copy of the shader's rules; change both together.
import numpy as np
rng=np.random.default_rng(7)
SP=dict(PSSP6=(.40,.24),POSE=(.10,.06),ACHY=(.28,.15),HECO26=(.25,.12),LECI4=(.75,.45),DISP=(.14,.15),SPAI=(.35,.20),CAGE2=(.29,.18),BRMA4=(.42,.24))
PR=[("bunchgrass",23,[("PSSP6",.40),("POSE",.35),("ACHY",.15),("HECO26",.10)]),("wildrye",6,[("LECI4",.45),("DISP",.25),("SPAI",.20),("POSE",.10)]),
("saltgrass",8,[("DISP",.50),("SPAI",.30),("LECI4",.10),("POSE",.10)]),("oak floor",12,[("PSSP6",.40),("POSE",.30),("HECO26",.15),("ACHY",.15)]),("aspen floor",26,[("CAGE2",.50),("BRMA4",.38),("POSE",.12)])]
L=8.; C=.25; U=.00233
def noise(p,cell):
    o=rng.random(2)*99; g=rng.random((160,160))*255; q=p/cell+o; i=q.astype(int); f=q-i
    return (g[i[:,0]%160,i[:,1]%160]*(1-f[:,0])+g[(i[:,0]+1)%160,i[:,1]%160]*f[:,0])*(1-f[:,1])+(g[i[:,0]%160,(i[:,1]+1)%160]*(1-f[:,0])+g[(i[:,0]+1)%160,(i[:,1]+1)%160]*f[:,0])*f[:,1]
def smooth(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
def look(pt,root,h,r,low,cells): # as tuft_foot; cells: search +-2 cells, or None for all within 2 m
    th=np.zeros(len(pt)); sky=np.ones(len(pt)); dep=np.zeros((len(low),len(pt)))
    for a in range(0,len(pt),100):
        s=slice(a,a+100); d=root[None]-pt[s][:,None]; l=np.hypot(d[...,0],d[...,1])
        ok=np.all(np.abs(np.floor(root/C)[None]-np.floor(pt[s]/C)[:,None])<=2,2) if cells else l<2
        th[s]=np.max(np.where(ok,1-smooth(.2,1.35,l/r),0),1)
        sky[s]=np.prod(np.where(ok,1-.45*np.exp(-l*l/(.30*r*r))*np.clip(h*8,0,1),1),1)
        for n,w in enumerate(low):
            t=np.clip((d[...,0]*w)/(w*w),.12*h,.8*h); ax=d[...,0]-w*t; q=(ax**2+d[...,1]**2)/(.40*r*r)
            dep[n,s]=np.sum(np.where(ok&(q<12),np.exp(-q)*.9*np.clip(h*6,0,1),0),1)
    return th,np.maximum(sky,.42),.24+.76*np.exp(-.9*dep)
for name,den,mix in PR:
    A=[];B=[];lost={};tot={}
    for rep in range(8):
        n=rng.poisson(den*1.95*L*L); p=rng.random((n,2))*L
        pd=(2*noise(p,U*2**17)+2*noise(p,U*2**15)+2*noise(p,U*2**13)+noise(p,U*2**11))/7
        k=rng.random(n)<(13+pd*486/255)/256/1.95; p=p[k]; n=len(p)
        gr=noise(p,U*1024)-127; hs=(.75+.5*rng.random(n))*(1+gr*.72/128)
        sp=rng.choice(len(mix),n,p=np.array([m[1] for m in mix])/sum(m[1] for m in mix))
        leaf=np.array([SP[m[0]][0] for m in mix])[sp]*hs; cr=np.array([SP[m[0]][1] for m in mix])[sp]*hs
        h=.8*leaf; ce=np.floor(p/C).astype(int); key=ce[:,0]*1000+ce[:,1]; o=np.lexsort((-h,key)); first=np.r_[True,key[o][1:]!=key[o][:-1]]; win=o[first]
        for j,m in enumerate(mix): lost[m[0]]=lost.get(m[0],0)+np.sum(sp==j)-np.sum(sp[win]==j); tot[m[0]]=tot.get(m[0],0)+np.sum(sp==j)
        pt=2+rng.random((110,2))*(L-4); low=[1/np.tan(np.radians(e)) if e>20.5 else 1/.35*np.cos(np.radians(e)) for e in (20,45)]
        A.append(look(pt,p[win],h[win],np.maximum(np.minimum(np.floor(cr[win]*100),63)*.01,.02),low,True))
        B.append(look(pt,p,h,np.maximum(cr,.02),low,False))
    f=lambda X:(np.concatenate([x[0] for x in X]),np.concatenate([x[1] for x in X]),np.concatenate([x[2] for x in X],1))
    a,b=f(A),f(B); q=lambda t:np.histogram(t,[0,.05,.2,.4,.6,.8,1.01])[0]/len(t)
    print(f"{name:12s} shipped thatch {a[0].mean():.2f} sky {a[1].mean():.2f} sun20 {a[2][0].mean():.2f} sun45 {a[2][1].mean():.2f} | every tuft thatch {b[0].mean():.2f} sky {b[1].mean():.2f} sun20 {b[2][0].mean():.2f} sun45 {b[2][1].mean():.2f} | const .32 .86 .80")
    print("   thatch shares 0-.05-.2-.4-.6-.8-1:",np.round(q(a[0]),2),"| not in the map:",{k:round(lost[k]/tot[k],2) for k in tot})
