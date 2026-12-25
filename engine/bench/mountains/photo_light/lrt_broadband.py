# Broadband (kato2) and visible direct/diffuse for the SOLRAD station and given sun; fit AOD to the measured pair.
import sys, math, tempfile, json
from pathlib import Path
import numpy as np
sys.path[:0]=['/data/stw/swarm/hour-1600/engine/layers/atmosphere/tools/reference','/data/stw/swarm/hour-1600/engine/layers/lighting-gi/tools']
import libradtran_ref as lr, vv014_path_lrt as vp
from datetime import datetime, timezone
W=Path('/home/roman/stw-swarm-scratch/hour-1600/lrt'); W.mkdir(exist_ok=True)
lr.WORK=W; lr.SITE_ALT_KM=1.288; lr.ALBEDO=0.2
def setup(aod):
    lr.AOD550=aod; lr.prep()
def run(lines):
    with tempfile.TemporaryDirectory(dir=W) as t: return lr.run_uvspec(lines,t)[1]
def broad(sza,h2o,dist2):
    l=[x for x in lr.common_lines(True) if not x.startswith(('source','wavelength','mol_abs'))]
    l+=['source solar '+str(lr.LRT/'data/solar_flux/kato'), 'mol_abs_param kato2','output_process sum',f'mol_modify H2O {h2o} MM',f'sza {sza}','rte_solver disort','number_of_streams 8','pseudospherical','output_user edir edn']
    a=[float(x) for x in run(l).split()]
    return a[0]*dist2/math.cos(math.radians(sza)),a[1]*dist2
def vis(sza,dist2):
    l=lr.common_lines(True)+[f'sza {sza}','rte_solver disort','number_of_streams 16','pseudospherical','output_user lambda edir edn']
    a=np.array([[float(x) for x in r.split()] for r in run(l).splitlines() if r.strip()])
    return a[:,1]*dist2,a[:,2]*dist2
if __name__=='__main__':
    t=datetime.fromisoformat(sys.argv[1]).replace(tzinfo=timezone.utc)
    el,ela,az=vp.noaa_sun(t,40.77,-111.95); sza=90-el
    n=t.timetuple().tm_yday; dist2=1/(1-0.01672*math.cos(math.radians(0.9856*(n-4))))**2
    print('sun el %.2f az %.1f, 1/d2 %.4f'%(el,az,dist2))
    for aod in [float(x) for x in sys.argv[2].split(',')]:
        import io,contextlib
        with contextlib.redirect_stdout(io.StringIO()): setup(aod)
        for h in [float(x) for x in sys.argv[3].split(',')]:
            d,s=broad(sza,h,dist2); c=math.cos(math.radians(sza))
            print(f'aod {aod} h2o {h} mm: broadband DNI {d:.1f} DHI {s:.1f} sky/sun {s/d/c:.3f}')
        ed,es=vis(sza,dist2)
        rd,yd=lr.to_rgb(ed)[0],None; rs=lr.to_rgb(es)[0]
        print('   rec709 direct-on-level',np.round(np.array(rd)/1000,2),'diffuse',np.round(np.array(rs)/1000,2),'ratio rgb',np.round(np.array(rs)/np.array(rd),3))
        for nm,x in(('direct',ed),('sky',es),('global',ed+es)):
            q=lr.to_rgb(x); print('   ',nm,'xyz/rgb',[np.round(np.array(v),4).tolist() for v in q])
