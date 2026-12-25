import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from rgl import *
FIT=[(443297,4494186),(443233,4494058),(443361,4493994),(442413,4494158),(442349,4494222),(442477,4494094),(443856,4494132),(440535,4493816)]
TEST=[(442796,4493813),(442924,4493813),(442860,4493685),(444204,4494192),(444332,4494128),(444204,4494064)]
def B(c):
    p=np.pad(c,1,mode='edge');k=lambda a,ax:(np.take(a,range(0,a.shape[ax]-2),ax)+4*np.take(a,range(1,a.shape[ax]-1),ax)+np.take(a,range(2,a.shape[ax]),ax))/6
    return k(k(p,0),1)
def bw(t): return [(1-t)**3/6,(3*t**3-6*t*t+4)/6,(-3*t**3+3*t*t+3*t+1)/6,t**3/6]
def surf(c,b=32,lo=3,n=4):
    x=(np.arange(n*b)+.5)/b+lo-.5;i=np.floor(x).astype(int);W=np.zeros((n*b,c.shape[0]));w=bw(x-i)
    for k in range(4): W[np.arange(n*b),i-1+k]=w[k]
    return W@c@W.T
def octs(h):
    a=h;o=[]
    while a.shape[0]>=2 and a.shape[0]%2==0:
        b=(a[::2,::2]+a[1::2,::2]+a[::2,1::2]+a[1::2,1::2])/4;o.append(np.sqrt(np.mean((a-b.repeat(2,0).repeat(2,1))**2)));a=b
    return o
def grads(h,k): return (h[k:-k,2*k:]-h[k:-k,:-2*k])/(2*k),(h[2*k:,k:-k]-h[:-2*k,k:-k])/(2*k)
raw=[]
for nm,W in(('FIT',FIT),('TEST',TEST)):
    print('const %s: &[Window] = &['%nm)
    for E,N in W:
        H=win(E,N,320)[::-1]               # rows run north
        assert np.isfinite(H).all()
        m=H.reshape(10,32,10,32).mean((1,3));z=m.mean();m=np.round(m-z,1);c=m.copy()
        for _ in range(25): c+=m-B(c)
        C=surf(c);S=surf(m);h=H[96:-96,96:-96]-z;r=h-C
        gx,gy=grads(h,1);q=np.quantile(np.degrees(np.arctan(np.hypot(gx,gy))),[.1,.25,.5,.75,.9,.99],method='lower')
        rx,ry=grads(r,2);sx,sy=grads(S,2);g=np.hypot(sx,sy);u=(rx*sx+ry*sy)/g;v=(ry*sx-rx*sy)/g
        A=.5*np.log2((u*u).mean()/(v*v).mean());raw.append(np.stack([h,C]))
        print('    Window { at: [%d, %d], elev: %.0f.0, slopes: %s, octaves: %s, across: %.2f, cells: %s },'%(E,N,z,[float(round(x,1)) for x in q],[round(float(x),3) for x in octs(r)[:5]],A,[float(round(x,1)) for x in m.ravel()]))
    print('];')
np.save('/root/l6/form-rockglaciers/out/raw.npy',np.array(raw,'f4'))
