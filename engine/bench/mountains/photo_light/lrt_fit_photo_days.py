import lrt16 as L,sys,math,io,contextlib,json
from datetime import datetime,timezone
import libradtran_ref as lr, vv014_path_lrt as vp
from pathlib import Path
C={'vv014':('2008-06-12T00:52',745.,52.5),'vv001':('2015-07-05T23:21',845.,78.6),'vv009':('2016-07-06T20:36',888.,105.),'h1600':('2026-07-15T22:00',844.,111.)}
v=sys.argv[1]; W=L.W/v; W.mkdir(exist_ok=True); L.W=W; lr.WORK=W
t,dni,dhi=C[v]; t=datetime.fromisoformat(t).replace(tzinfo=timezone.utc); el,_,_=vp.noaa_sun(t,40.77,-111.95)
n=t.timetuple().tm_yday; k=1/(1-0.01672*math.cos(math.radians(0.9856*(n-4))))**2
r=[]
for aod in (0.02,0.08,0.16):
    with contextlib.redirect_stdout(io.StringIO()): L.setup(aod)
    for h in ((10,25) if aod==0.08 else (15,)):
        a=L.broad(90-el,h,k); r.append((aod,h,*[round(x,1) for x in a]))
        print(v,'sun el',round(el,2),'aod',aod,'h2o',h,'DNI %.1f DHI %.1f'%a,'| measured',dni,dhi,flush=True)
