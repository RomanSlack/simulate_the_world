#!/usr/bin/env python3
"""Surface horizons, rock fragments and parent material of the mapped soils from NRCS Soil Data Access.
Writes $STW_DATA/raw/soils/*.jsonl, flushed per request."""
import json, os, urllib.request, glob
os.chdir(os.path.join(os.environ.get('STW_DATA', '/data/stw'), 'raw/soils'))
rows = []
for f in sorted(glob.glob('../ecology/sda/components_*.json')):
    t=json.load(open(f)).get('Table') or []
    if t: h=t[0]; rows+= [dict(zip(h,r)) for r in t[1:]]
mk=sorted({r['mukey'] for r in rows}); print(len(rows),len(mk))
def q(sql):
    b=json.dumps(dict(query=sql,format='JSON+COLUMNNAME')).encode()
    r=urllib.request.Request('https://sdmdataaccess.sc.egov.usda.gov/Tabular/post.rest',data=b,headers={'Content-Type':'application/json','User-Agent':'research-fetch/1.0'})
    d=json.load(urllib.request.urlopen(r,timeout=120)).get('Table') or []
    return [dict(zip(d[0],x)) for x in d[1:]]
def run(name,tmpl):
    out=open(name+'.jsonl','w'); n=0
    for i in range(0,len(mk),150):
        for r in q(tmpl%','.join("'%s'"%m for m in mk[i:i+150])): out.write(json.dumps(r)+'\n'); n+=1
        out.flush()
    print(name,n)
run('horizons',"SELECT c.mukey,c.cokey,c.compname,c.comppct_r,c.albedodry_r,h.chkey,h.hzname,h.hzdept_r,h.hzdepb_r,h.sandtotal_r,h.silttotal_r,h.claytotal_r,h.om_r,h.ec_r,h.sar_r,h.caco3_r,h.gypsum_r,t.texture FROM component c JOIN chorizon h ON h.cokey=c.cokey LEFT JOIN chtexturegrp t ON t.chkey=h.chkey AND t.rvindicator='Yes' WHERE c.mukey IN (%s) AND h.hzdept_r<=5")
run('frags',"SELECT c.mukey,c.cokey,h.chkey,h.hzdept_r,f.fragvol_r,f.fragsize_l,f.fragsize_r,f.fragsize_h,f.fragkind FROM component c JOIN chorizon h ON h.cokey=c.cokey JOIN chfrags f ON f.chkey=h.chkey WHERE c.mukey IN (%s) AND h.hzdept_r<=5")
run('surffrags',"SELECT c.mukey,c.cokey,s.sfragcov_r,s.sfragsize_l,s.sfragsize_r,s.sfragsize_h,s.sfragkind FROM component c JOIN cosurffrags s ON s.cokey=c.cokey WHERE c.mukey IN (%s)")
run('parent',"SELECT c.mukey,c.cokey,g.pmgroupname FROM component c JOIN copmgrp g ON g.cokey=c.cokey WHERE c.mukey IN (%s) AND g.rvindicator='Yes'")
