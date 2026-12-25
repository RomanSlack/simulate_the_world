import sys, numpy as np
from PIL import Image
# bands.py y0 y1 n path... : mean linear RGB per horizontal band
y0,y1,n=map(int,sys.argv[1:4])
r=[]
for p in sys.argv[4:]:
    a=(np.asarray(Image.open(p).convert('RGB'))/255.)**2.2
    r.append([a[y0+(y1-y0)*k//n:y0+(y1-y0)*(k+1)//n].mean((0,1)) for k in range(n)])
for k in range(n):
    print(y0+(y1-y0)*k//n, '  '.join('%.4f %.4f %.4f'%tuple(x[k]) for x in r), ' ratio', *['%.2f'%(x[k].sum()/r[0][k].sum()) for x in r[1:]])
