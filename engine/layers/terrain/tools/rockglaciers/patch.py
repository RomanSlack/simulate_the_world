import numpy as np
from scipy.ndimage import gaussian_filter as g
raw=np.load('/root/l6/form-rockglaciers/out/raw.npy').astype(float);G=np.fromfile('/root/l6/form-rockglaciers/out/gen.bin','<f4').reshape(-1,128,128).astype(float)
def f(r):
    o=[]
    for s in(1,2,4):
        b=g(r,s)-g(r,2*s);l=.5*np.log(g(b*b,10)[8:-8:8,8:-8:8]);o.append(l.std())
        o.append((b**4).mean()/(b*b).mean()**2)
    return np.array(o)
L=np.array([f(h-c) for h,c in raw]);O=np.array([f(x) for x in G])
print('spread of ln local rms, kurtosis; at 3 scales')
for n,s in(('fit',slice(0,8)),('test',slice(8,14))): print(n,'lidar',L[s].mean(0).round(2),'ours',O[s].mean(0).round(2))
