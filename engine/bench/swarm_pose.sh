# Sourced: camera arguments of the swarm poses (perf lane).
export FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
pose() {
  case $1 in
    owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00";;
    owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
    valley-trees) echo "--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00";;
    olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
    grove) echo "--stand 40.632404,-111.642418,20,4 --eye 1.7 --fov 50 --utc 2012-06-25T20:00";;
    oak-air) echo "--stand 40.6700,-111.7900,110,-15 --eye 120 --fov 45 --utc 2012-06-26T00:30";;
    oak-in) echo "--stand 40.6700,-111.7900,110,2 --utc 2012-06-26T00:30";;
    vv0*) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))";;
  esac
}
