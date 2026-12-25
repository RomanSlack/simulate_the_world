# Sourced: camera arguments of the swarm poses (perf lane).
export FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
pose() {
  case $1 in
    owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00";;
    owner-lowsun) echo "--stand $P,120,4 --utc 2012-06-26T01:45";;
    snow) echo "--scene fresh-snow";;
    owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
    valley-trees) echo "--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00";;
    pan-*) echo "--stand $P,${1#pan-},1 --utc 2012-06-26T01:30";; # low sun, any heading
    olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
    vv014) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))";;
  esac
}
