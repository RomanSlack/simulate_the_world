#!/bin/bash
# Per-pass GPU cost at the four swarm poses, 1920x1080, everything on (perf lane, ADR 0111).
# Runs on the pod: STW_REMOTE_WT=/root/wt tools/remote bench/swarm_perf.sh OUT_DIR [extra stw flags...]
# LOCK=excl takes the exclusive GPU lock (perf lane only, under 60 s in total), otherwise shared:
# then the numbers are indicative. POSES="owner vv014" limits the set. BIN=path tests another build.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
export BIN=${BIN:-$CARGO_TARGET_DIR/release/stw} OUT WARM=${WARM:-500}
[ "${LOCK:-}" = excl ] && L="" || L=--shared
export FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
pose() {
  case $1 in
    owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00";;
    owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00";;
    valley-trees) echo "--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00";;
    olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
    vv014) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['vv014'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))";;
  esac
}
SCRIPT="cd $PWD; "
# VARIANTS="a|K=V b|K2=V2": one environment per variant (use quotes-free values), default one plain run
for n in ${POSES:-owner valley-trees vv014 olympus-air}; do for v in ${VARIANTS:-""}; do [ "$v" = '""' ] && v=""
  e=""; [ -n "$v" ] && { e="env ${v#*|}"; d="$OUT/$n.${v%%|*}"; } || d="$OUT/$n"
  mkdir -p "$d"
  SCRIPT+="timeout ${TMO:-$([ "${LOCK:-}" = excl ] && echo 25 || echo 200)} $e $BIN --headless --no-hud --size 1920x1080 --shots 0 --shots-dir $d --warm $WARM --per-pass --stats $d/stats.jsonl $(pose "$n") $FULL $* > $d/log.txt 2>&1 || echo FAIL $d; "
done; done
SMI="nvidia-smi --query-gpu=pstate,clocks.gr,utilization.gpu --format=csv,noheader,nounits -lms 200"
tools/gpu-lock $L timeout ${CAP:-$([ "${LOCK:-}" = excl ] && echo 58 || echo 900)} bash -c "date +%s > $OUT/t0; timeout 58 $SMI > $OUT/smi.csv & S=\$!; $SCRIPT kill \$S" 2>&1
echo "held $(( $(date +%s) - $(cat $OUT/t0) )) s"
python3 bench/swarm_perf.py "$OUT"
