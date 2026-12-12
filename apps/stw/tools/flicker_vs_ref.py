#!/usr/bin/env python3
"""cmp.py REF VIDEO...: ground region (rows below 55%) luma per frame. For each video: d2 (mean
|L_t - (L_t-1 + L_t+1)/2|), excess d2 over the reference's, and RMSE / mean abs error against
the reference frame by frame (blur and ghosting), and tflick: mean |(f_t - f_t-1) - (r_t - r_t-1)|,
frame-to-frame change the reference does not have (flicker relative to the truth)."""
import json, subprocess, sys
import numpy as np
def load(p):
    pr = subprocess.run(["ffprobe","-v","error","-select_streams","v:0","-show_entries","stream=width,height","-of","csv=p=0",p],capture_output=True,text=True,check=True)
    w,h = map(int, pr.stdout.strip().split(",")[:2])
    raw = subprocess.run(["ffmpeg","-loglevel","error","-i",p,"-f","rawvideo","-pix_fmt","gray","-"],capture_output=True,check=True).stdout
    return np.frombuffer(raw,np.uint8).reshape(-1,h,w)[:,int(h*0.55):,:].astype(np.float32)
def d2(f): return float(np.abs(f[1:-1]-0.5*(f[:-2]+f[2:])).mean())
ref = load(sys.argv[1]); dr = d2(ref)
print(json.dumps({"video": sys.argv[1], "d2": round(dr,3)}))
for p in sys.argv[2:]:
    f = load(p); n = min(len(f), len(ref)); e = f[:n]-ref[:n]
    print(json.dumps({"video": p, "d2": round(d2(f),3), "d2_excess": round(d2(f)-dr,3), "mae": round(float(np.abs(e).mean()),3), "rmse": round(float(np.sqrt((e*e).mean())),3), "bias": round(float(e.mean()),3), "tflick": round(float(np.abs(np.diff(f[:n],axis=0)-np.diff(ref[:n],axis=0)).mean()),3)}))
