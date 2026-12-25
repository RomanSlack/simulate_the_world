import sys,glob,os,numpy as np,tifffile
from PIL import Image,ImageDraw
def load(p):
    with tifffile.TiffFile(p) as t:
        a=t.pages[0].asarray().astype("f4"); s=t.pages[0].tags[33550].value; o=t.pages[0].tags[33922].value
    a[(a<-1000)|(a>9000)]=np.nan
    return a,s[0],o[3],o[4]
def hs(a,dx,ve=1,az=315,alt=35):
    gy,gx=np.gradient(a,dx); gx*=ve;gy*=-ve
    az,alt=np.radians(az),np.radians(alt)
    l=(np.sin(alt)-np.cos(alt)*(np.sin(az)*gx+np.cos(az)*gy))/np.sqrt(1+gx*gx+gy*gy)
    return (np.clip(l,0,1)*255)
if __name__=="__main__":
    fs=sorted(glob.glob("/root/l6/lidar/ugrc_wasatch_2013_0p5m/[afv]*.tif"))
    W=640;im=Image.new("L",(W*4,W*((len(fs)+3)//4)))
    for k,f in enumerate(fs):
        a,dx,x,y=load(f); print(os.path.basename(f),a.shape,dx,x,y,np.nanmin(a),np.nanmax(a),flush=True)
        n=min(a.shape)//W; b=a[:W*n,:W*n].reshape(W,n,W,n).mean((1,3))
        h=np.nan_to_num(hs(b,dx*n,3)).astype("u1"); t=Image.fromarray(h); ImageDraw.Draw(t).text((5,5),os.path.basename(f)[:-4],fill=255)
        im.paste(t,(W*(k%4),W*(k//4)))
    im.save("ov.jpg",quality=85)
