import json,sys,csv
import numpy as np
for d in sys.argv[1:]:
    ls=[];tot=[]
    for l in open(d+'/stats.jsonl'):
        x=json.loads(l)
        if x.get('type')=='gpu' and x.get('graph_frame',0)>=100:
            ls.append(x['passes'].get('lighting.sun',0)); tot.append(x['gpu_ms_total'])
    rows=[r for r in csv.reader(open(d+'/clocks.csv'))]
    cl=sorted(int(r[2].split()[0]) for r in rows if len(r)>3)
    print(f"{d:32s} frames>=100: {len(ls)} lighting.sun p50 {np.percentile(ls,50):.3f} p99 {np.percentile(ls,99):.3f} | total p50 {np.percentile(tot,50):.2f} p99 {np.percentile(tot,99):.2f} | clock med {cl[len(cl)//2]} p10 {cl[len(cl)//10]}")
