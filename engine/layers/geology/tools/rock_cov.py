import sys
import numpy as np
from PIL import Image
a=np.asarray(Image.open(sys.argv[1])).astype(int)
r,g,b=a[...,0],a[...,1],a[...,2]
H=a.shape[0]
terr=(b>215)&(((r<60)|(r>200))&((g<60)|(g>200)))
rows=np.arange(H)[:,None]
for name,m in (("all",terr),("top half",terr&(rows<H//2)),("bottom half",terr&(rows>=H//2))):
    print(name, m.sum(), "cover %.3f fraction %.3f"%((r[m]>128).mean(), (g[m]>128).mean()))
