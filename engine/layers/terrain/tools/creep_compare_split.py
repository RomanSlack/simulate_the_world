"""Per window comparison of the last run of creep_compare.py (cmp_test.f32), without drawn windows that overlap the six of creep.rs."""
import sys; sys.argv=["x","y","z","test"]
import numpy as np
import creep_compare as C
at,real,base,falls=C.prepare("test"); n=len(at)
m=np.fromfile("cmp_test.f32","<f4").reshape(n,2,128,128)
L=C.rows(real,base,falls); G=[C.rows([(v,v) for v in m[:,k]],base,falls) for k in (0,1)]
def sc(g,idx,k=None):
    r=np.array([np.abs(np.log(g[i]["rms"]/L[i]["rms"])) for i in idx]); s=np.array([np.abs(g[i]["slope"]-L[i]["slope"]).mean() for i in idx])
    return r.mean(1),r[:,:4].mean(1),s
own=[i for i in range(6,n) if min(max(abs(at[i][0]-a),abs(at[i][1]-b)) for a,b in C.THEIRS)>=128]
print("independent drawn",len(own),[at[i] for i in own])
for name,idx in (("its six",range(6)),("first two independent",own[:2]),("independent",own)):
    A,B=sc(G[0],idx),sc(G[1],idx)
    for lab,a,b in zip(("octaves 1-16","octaves 1-8","slopes"),A,B): print(name,lab,"b2",round(a.mean(),3),"creep",round(b.mean(),3),"b2 better in",int((a<b).sum()),"of",len(a))
