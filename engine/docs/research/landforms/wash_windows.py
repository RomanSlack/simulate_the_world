# 64 m windows centred on wash sections: slope quantiles, octave relief about a 32 m smooth surface, section numbers
import sys,json,numpy as np
from scipy import ndimage as ndi
from wash_look import load
sys.path.insert(0,"/root/wt/form-washes/layers/terrain/tools")
f=sys.argv[1]; a,dx,e0,n0=load("/root/l6/lidar/ugrc_wasatch_2013_0p5m/"+f+".tif"); d=np.load(f+".npz"); r,m,S,t=d["r"],d["m"],d["S"],d["t"]
def coarse(z,dx):
    ok=np.isfinite(z); s=16/dx/np.sqrt(3)*1.0   # triangle-like support of a bilinear 32 m cell: sigma 13 m
    s=13/dx; g=lambda v: ndi.gaussian_filter(v,s)
    return g(np.where(ok,z,0))/np.maximum(g(ok.astype("f8")),1e-6)
if __name__=="__main__":
    C=coarse(a,dx); z=a-C; ok=np.isfinite(a); out=[];used=[]
    from landform_stats import slopes,octaves
    good=(m[:,1]>.3)&(S>.01)&(S<.16)
    for k in np.nonzero(good)[0]:
        y,x=int(r[k,0]*2),int(r[k,1]*2)
        if any(abs(y-u)<128 and abs(x-v)<128 for u,v in used): continue
        if y<64 or x<64: continue
        w=a[y-64:y+64,x-64:x+64]
        if w.shape!=(128,128) or not np.isfinite(w).all(): continue
        used.append((y,x)); w2=z[y-64:y+64,x-64:x+64]
        near=(abs(r[:,0]*2-y)<64)&(abs(r[:,1]*2-x)<64)&good
        q=m[near]; 
        o=dict(e=round(e0+x*dx),n=round(n0-y*dx),S=round(float(np.hypot(*[np.gradient(C[y-64:y+64,x-64:x+64],dx)[i].mean() for i in (0,1)])),3),A=int(np.median(r[near,3])),floor=round(float(np.median(q[:,0])),1),low=round(float(np.median(q[:,1])),2),high=round(float(np.median(q[:,2])),2),steep=round(float(np.degrees(np.arctan(np.median(q[:,5])))),1),slopes=np.round(slopes(w,dx),1).tolist(),oct=np.round(octaves(w2)[:6],3).tolist())
        out.append(o); print(json.dumps(o))
    if out: print(f,"MED",len(out),"S",np.median([o["S"] for o in out]),"floor",np.median([o["floor"] for o in out]),"low",np.median([o["low"] for o in out]),"high",np.median([o["high"] for o in out]),"steep",np.median([o["steep"] for o in out]),"slopes",np.median([o["slopes"] for o in out],0),"oct",np.round(np.median([o["oct"] for o in out],0),3))
