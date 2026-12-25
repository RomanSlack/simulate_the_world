import numpy as np,sys
a=np.fromfile(sys.argv[1]+'/cloudaux.f32',np.float32).reshape(540,960,4)
u=lambda x,b:(x.astype(np.int64)%b, x.astype(np.int64)//b)
pf,sf=u(a[...,0],4096); col,deep=u(a[...,1],1024); it,lit=u(a[...,3],1024)
sky=a[...,2]>1e29; o=[]
def r(n,m):
    if m.sum(): o.append(f"{sys.argv[2]:20s} {n:8s} px {100*m.mean():5.1f}% prim {pf[m].mean():6.1f} sun {sf[m].mean():6.1f} col {col[m].mean():5.1f} it {it[m].mean():6.1f} lit {lit[m].mean():5.1f} deep {deep[m].mean():5.1f}")
r('all',it>=0); r('lit',lit>0); r('unlit',(it>1)&(lit==0)); r('terrain',(it>1)&~sky)
w='   warp max mean:'
for n,x in (('prim',pf),('sun',sf),('it',it),('lit',lit)):
    b=x[:536].reshape(134,4,120,8); w+=f" {n} {b.max((1,3)).mean():.1f}"
print('\n'.join(o+[w]),flush=True)
