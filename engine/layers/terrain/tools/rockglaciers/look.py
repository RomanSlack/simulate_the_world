import sys;sys.path.insert(0,'/root/l6/form-rockglaciers/py')
from rgl import *
raw=np.load('/root/l6/form-rockglaciers/out/raw.npy');g=np.fromfile('/root/l6/form-rockglaciers/out/gen.bin','<f4').reshape(-1,128,128)
idx=[2,3,4,8,11,12];z=2.4;w=int(128*z);im=Image.new('L',(len(idx)*(w+4),3*(w+4)),255)
for k,i in enumerate(idx):
    h,c=raw[i]
    for r,a in enumerate((h,c,c+g[i])): im.paste(Image.fromarray(shade(a[::-1].astype(float))).resize((w,w),Image.BICUBIC),(k*(w+4),r*(w+4)))
im.save('/root/l6/form-rockglaciers/out/%s.jpg'%sys.argv[1],quality=82)
