import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from meas import *
from PIL import ImageDraw as ID
def mask(poly,e0,n0,S):
    m=Image.new("1",(S,S));ID.Draw(m).polygon([(x-e0,n0-y) for x,y in poly],fill=1);return np.array(m)
# per 32 m cell on a 16 m stride: residual against fields of the coarse surface
rows=[]
def maps(E,N,S=640):
    H=win(E,N,S);ok=np.isfinite(H);H=np.where(ok,H,np.nanmean(H));C=coarse(H);r=H-C
    # curvature and fall from the coarse surface smoothed over about one cell, as form-place does
    G=gaussian_filter(C,16);gy,gx=np.gradient(G);gy=-gy
    xx=np.gradient(gx,axis=1);xy=-np.gradient(gx,axis=0);yy=-np.gradient(gy,axis=0)
    g=np.hypot(gx,gy)+1e-6;dx,dy=-gx/g,-gy/g
    cu=xx*dx*dx+2*xy*dx*dy+yy*dy*dy;cv=xx*dy*dy-2*xy*dx*dy+yy*dx*dx
    f=gaussian_filter(r,1.5);fy,fx=np.gradient(f);fy=-fy
    u=fx*dx+fy*dy;v=-fx*dy+fy*dx
    b=lambda a:gaussian_filter(a,10)
    bands=[np.sqrt(b((gaussian_filter(r,s)-gaussian_filter(r,2*s))**2)) for s in(.7,1.4,2.8,5.6)]
    ok=~(gaussian_filter((~ok).astype(float),20)>1e-3)
    # normal structure: strength of the local direction, and its angle to the fall
    a,d,c=b(u*u),b(v*v),b(u*v);coh=np.hypot(a-d,2*c)/(a+d);ang=.5*np.degrees(np.arctan2(2*c,a-d))
    return dict(H=H,C=C,r=r,g=g,cu=cu,cv=cv,A=np.log2(a/d)/2,coh=coh,ang=ang,bands=bands,ok=ok)
def rowsof(i,out=False):
    o=O[i];M=maps(o['E'],o['N']);yy,xx=np.mgrid[48:640-48:16,48:640-48:16]
    e=o['E']-320+xx;n=o['N']+320-yy
    I=mask(o["poly"],o["E"]-320,o["N"]+320,640)[yy,xx]
    k=(~I if out else I)&M['ok'][yy,xx];y,x=yy[k],xx[k]
    return [(i,split(a,b),M['g'][q],M['cu'][q],M['cv'][q],M['A'][q],M['coh'][q],abs(M['ang'][q]),*[z[q] for z in M['bands']]) for a,b,q in zip(e[k],n[k],zip(y,x))]
if __name__=='__main__':
    ids=[8716,8735,8718,8737,8743,8738]
    R=sum([rowsof(i) for i in ids],[]);Q=sum([rowsof(i,True) for i in ids],[])
    for name,sp in(('fit','fit'),('test','test')):
        a=np.array([r[2:] for r in R if r[1]==sp]);b=np.array([r[2:] for r in Q if r[1]==sp and r[2]<.6])
        print(name,len(a),'in: slope %.2f coh %.2f A %.2f  bands'%tuple(np.median(a[:,[0,4,3]],0)),np.median(a[:,6:],0).round(3),'| around: bands',np.median(b[:,6:],0).round(3),'coh %.2f'%np.median(b[:,4]))
        print('  angle to the fall (0 = ridges across the fall) hist 15deg',np.histogram(a[:,5],np.arange(0,91,15))[0]/len(a))
        for nm,c in(('slope',0),('cu',1),('cv',2)):
            q=np.quantile(a[:,c],[0,.2,.4,.6,.8,1])
            print('  ',nm,[('%.3f'%((q[k]+q[k+1])/2),'A%.2f'%a[m,3].mean(),'b8-16 %.2f'%np.median(a[m,9]),'b2 %.3f'%np.median(a[m,7])) for k in range(5) for m in [(a[:,c]>=q[k])&(a[:,c]<=q[k+1])]])
        X=np.c_[np.ones(len(a)),a[:,0]-.4,a[:,1]*30,a[:,2]*30];
        for nm,y in(('A',a[:,3]),('ln b4',np.log(a[:,9])),('ln b2',np.log(a[:,7]))):
            c=np.linalg.lstsq(X,y,rcond=None)[0];print('   reg',nm,c.round(2),'R2 %.2f'%(1-((y-X@c)**2).sum()/((y-y.mean())**2).sum()))
