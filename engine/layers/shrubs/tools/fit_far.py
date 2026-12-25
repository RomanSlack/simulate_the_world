import numpy as np,sys
R=[l.split() for l in open(sys.argv[1])]
w=np.array([r[1:] for r in R if r[0]=='walk'],float); print('walk cases',len(w),'max mean error',w[:,6].max())
d=np.array([r[1:] for r in R if r[0]=='mean'],float); c=d[:,0]; ln,vn,lv=d[:,13:16].T; o=np.ones(len(d))
k=(d[:,5]>.01)&(d[:,6]>1e-4); print('gap rms',np.sqrt(np.mean((d[:,5]-d[:,6])**2)),'tau ratio',np.median(np.log(d[k,5])/np.log(d[k,6])))
g=np.minimum(d[:,5],.3); print('ground lit rms',np.sqrt(np.average((d[:,7]-d[:,8])**2,weights=g)),'bias',np.average(d[:,7]-d[:,8],weights=g))
for n,a in(('dir',9),('sky',11)):
  y=np.log(d[:,a]/d[:,a+1]); print(n,'mean',y.mean(),'std',y.std())
  for q,f in {'lin':[o,ln,vn,lv,c],'quad':[o,ln,vn,lv,c,ln*ln,ln*lv,lv*lv,ln*c,lv*c,vn*lv,vn*ln,vn*vn,c*c]}.items():
    A=np.stack(f,1); x,*_=np.linalg.lstsq(A,y,rcond=None); r=y-A@x; print(' ',q,'rms',r.std().round(4),'max',abs(r).max().round(3),x.round(3).tolist())
