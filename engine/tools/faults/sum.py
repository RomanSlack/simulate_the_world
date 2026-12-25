import json,collections,sys,numpy as np
D=[json.loads(l) for l in open(sys.argv[1])]
g=collections.defaultdict(list)
for d in D: g[(d["tile"][:26],int(d["e"]//1000),int(d["n"]//1000),d["split"])].append(d)
for k,v in sorted(g.items()):
  o=[d for d in v if d["ok"]]
  if len(o)>2:
    q=lambda n:np.percentile([d[n] for d in o],[10,50,90]).round(2).tolist()
    print(*k,len(v),len(o),"H",q("H"),"w",q("w"),"b",q("b"),"smax",q("smax"),"dip",q("dip_m"),"elev", int(np.median([d["elev"] for d in o])))
