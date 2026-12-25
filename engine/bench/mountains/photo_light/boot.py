# block bootstrap (32 x 32 cells) and threshold sensitivity of the plant/rock contrast and the light response
import re,sys,numpy as np
src=open('split3.py').read(); src=src[:src.index("D={};w={}")]
for v in('vv014','vv001','vv009'):
    sys.argv=['x',v,'dorf']; ns={}; exec(src,ns); S,M,EY,lit=ns['S'],ns['M'],ns['EY'],ns['lit']; c=ns['Lg']['cos']
    yy,xx=np.indices(M.shape); blk=(yy//32)*1000+xx//32; m=M&lit; ids,inv=np.unique(blk[m],return_inverse=True); idx=[np.nonzero(inv==i)[0] for i in range(len(ids))]
    P={n:(np.log(S[n]['Y'][m]/EY[m]),S[n]['gr'][m],S[n]['br'][m],np.log(S[n]['Y'][m])) for n in S}; cc=c[m]; rng=np.random.default_rng(1)
    def stat(i,dt=0):
        o=[]
        for n in P:
            l,g,b,y=(a[i] for a in P[n]); t={'photo':TH['photo'],'engine':TH['engine']}[n]+dt; ve=g>t
            hi,lo=cc[i]>.75,cc[i]<.6
            o+=[np.median(l[ve])-np.median(l[~ve]),np.median(b[ve])-np.median(b[~ve]),ve.mean(),np.mean([np.median(y[(ve==k)&hi])-np.median(y[(ve==k)&lo]) for k in(True,False)])]
        return np.array(o)
    TH={n:ns['otsu'](S[n]['gr'][M&lit]) for n in S}
    a=stat(np.arange(m.sum())); B=np.array([stat(np.concatenate([idx[j] for j in rng.integers(0,len(ids),len(ids))])) for _ in range(60)])
    s=B.std(0); 
    for j,nm in enumerate(('ln plants/rock Y','ln plants/rock B/R','plant share','ln Y cos>.75 / cos<.6')): 
        gap=a[j]-a[j+4]; print(v,f'{nm:24s} photo {a[j]:.3f}+-{s[j]:.3f} engine {a[j+4]:.3f}+-{s[j+4]:.3f} gap {gap:.3f}+-{(B[:,j]-B[:,j+4]).std():.3f} | thr -0.1: {stat(np.arange(m.sum()),-.1)[[j,j+4]].round(2)} +0.1: {stat(np.arange(m.sum()),.1)[[j,j+4]].round(2)}')
