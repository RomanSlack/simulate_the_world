"""Bloom dates of a species on the Wasatch front from public flowering records.

  bloom_records.py "Balsamorhiza sagittata" OUT.jsonl     (keep OUT outside git)

Records: iNaturalist, research grade, marked as in flower, position within 200 m, box 40.2 to
41.3 N, 111.3 to 112.2 W. Elevation: Open-Meteo (Copernicus 90 m). Method and results:
docs/research/species/balsamroot-lupine.md.
"""
import json, sys, time, urllib.request, urllib.parse
UA={"User-Agent":"phenology-table/1.0"}
def get(u):
    for k in range(3):
        try: return json.load(urllib.request.urlopen(urllib.request.Request(u,headers=UA),timeout=60))
        except Exception as e: print("retry",e,file=sys.stderr); time.sleep(5)
    raise SystemExit("failed "+u)
name,out=sys.argv[1],sys.argv[2]
rows=[]; page=1
while True:
    q=dict(taxon_name=name,term_id=12,term_value_id=13,swlat=40.2,swlng=-112.2,nelat=41.3,nelng=-111.3,quality_grade="research",per_page=200,page=page,geoprivacy="open",order_by="id")
    d=get("https://api.inaturalist.org/v1/observations?"+urllib.parse.urlencode(q))
    for o in d["results"]:
        if o.get("location") and o.get("observed_on") and (o.get("positional_accuracy") or 9e9)<=200:
            la,lo=o["location"].split(","); rows.append(dict(id=o["id"],date=o["observed_on"],lat=float(la),lon=float(lo)))
    print(name,d["total_results"],len(rows))
    if page*200>=d["total_results"] or page>=8: break
    page+=1; time.sleep(1.2)
with open(out,"w") as f:
    for i in range(0,len(rows),100):
        c=rows[i:i+100]
        e=get("https://api.open-meteo.com/v1/elevation?"+urllib.parse.urlencode(dict(latitude=",".join(f"{r['lat']:.5f}" for r in c),longitude=",".join(f"{r['lon']:.5f}" for r in c)),safe=","))["elevation"]
        for r,z in zip(c,e): r["elev"]=z; f.write(json.dumps(r)+"\n")
        f.flush(); time.sleep(1)
import datetime
import numpy as np
r=[json.loads(l) for l in open(out)]
z=np.array([x["elev"] for x in r]); d=np.array([datetime.date.fromisoformat(x["date"]).timetuple().tm_yday for x in r])
A=np.c_[np.ones(len(z)),(z-1500)/100]; ok=np.ones(len(z),bool)
for _ in range(5):
    c=np.linalg.lstsq(A[ok],d[ok],rcond=None)[0]; e=d-A@c; ok=np.abs(e)<3*e[ok].std()
print("days later per 100 m",c[1].round(2),"left out",(~ok).sum())
print("day at 1500 m (3.3 days per 100 m), percentiles 2.5 10 25 50 75 90 97.5",np.percentile(d[ok]-(z[ok]-1500)/100*3.3,[2.5,10,25,50,75,90,97.5]).round(1))
