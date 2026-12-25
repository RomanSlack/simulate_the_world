import sys,json,os
import numpy as np
from PIL import Image
R,T=sys.argv[1:3]
rd=lambda l,p:np.asarray(Image.open(f'{R}/{l}/{p}/shot-00000.ppm').convert('RGB')).astype(np.int16)
def oom(l,p): return 'Out of Memory' in open(f'{R}/{l}/{p}/log.txt').read()
for p in ('olympus-air','vv014','oak-air'):
    for l in ('0b','0c','1','62','63'):
        try:a,b=rd('0a',p),rd(l,p)
        except OSError:continue
        e=np.abs(a-b).max(2);print(f'{p} 0a against {l:3}: mean {e.mean():.4f} max {e.max()} over2 {100*(e>2).mean():.3f}% over16 {100*(e>16).mean():.4f}% bias {(b-a).mean():+.4f} oom {oom(l,p)}')
def tab(f,masks):
    if not os.path.exists(f):return
    B={}
    for l in open(f):
        try:r=json.loads(l)
        except Exception:continue
        if r.get('type')!='gpu' or r['graph_frame']<150 or not 6<=r['graph_frame']%24<=20:continue
        v=r['passes'].get('shrubs.surface')
        if v is not None:B.setdefault((r['graph_frame']//24)%len(masks),[]).append((r['graph_frame']//24,v))
    print(f)
    for k in sorted(B):
        v=np.array([x[1] for x in B[k]]);bl={}
        for t,x in B[k]:bl.setdefault(t,[]).append(x)
        print(f'  mask {masks[k]:>2} frames {len(v):4} min {v.min():.3f} p5 {np.percentile(v,5):.3f} p10 {np.percentile(v,10):.3f} p50 {np.median(v):.3f} | lowest frame per turn:',' '.join(f'{min(x):.2f}' for x in bl.values()))
for p in ('olympus-air','vv014','oak-air'): tab(f'{R}/time/{p}/stats.jsonl',[0,1,2,4,8,16,32,63])
for p in ('olympus-air','vv014'): tab(f'{T}/time/{p}/stats.jsonl',[0,2,63])
