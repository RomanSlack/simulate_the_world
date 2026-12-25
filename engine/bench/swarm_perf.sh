#!/bin/bash
# Per-pass GPU cost at the four swarm poses, 1920x1080, everything on (perf lane, ADR 0111).
# Runs on the pod: STW_REMOTE_WT=/root/wt tools/remote bench/swarm_perf.sh OUT_DIR [extra stw flags...]
# RUNS="label|pose|K=V,K2=V2|binary ..." (default: the four poses with $BIN). Each run loads and warms
# up under the shared lock, then waits idle (STW_GATE); the last 400 frames of every run are then
# drawn one run at a time, under the exclusive lock (LOCK=excl, perf lane only, a few seconds per
# run) or the shared one (numbers indicative only). Stills land next to the stats.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
export BIN=${BIN:-$CARGO_TARGET_DIR/release/stw} OUT WARM=${WARM:-700}
[ "${LOCK:-}" = excl ] && L="" || L=--shared
export OUT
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
[ -n "${RUNS:-}" ] || for n in ${POSES:-owner valley-trees vv014 olympus-air}; do RUNS+=" $n|$n||$BIN"; done
rm -rf "${OUT:?}"/*; : > "$OUT/cmds"; : > "$OUT/pids"
for r in $RUNS; do
  IFS='|' read -r label p e b <<< "$r"; mkdir -p "$OUT/$label"
  echo "env STW_GATE=$OUT/$label/gate ${e//,/ } ${b:-$BIN} --headless --no-hud --size 1920x1080 --shots 0 --shots-dir $OUT/$label --warm $WARM --per-pass --stats $OUT/$label/stats.jsonl $(pose "$p") $FULL $* > $OUT/$label/log.txt 2>&1" >> "$OUT/cmds"
done
trap 'kill $(cat "$OUT/pids") 2>/dev/null' EXIT
# Load: four at a time; a waiting run holds no lock and draws nothing.
split -l "${PAR:-4}" "$OUT/cmds" "$OUT/batch."
for f in "$OUT"/batch.*; do
  tools/gpu-lock --shared bash -c '
    exec 7>&- 8>&- 9>&-  # children keep no lock; the parent still holds it
    n=0; while read -r c; do setsid bash -c "exec $c" < /dev/null & echo $! >> $OUT/pids; n=$((n+1)); done < "$1"
    for i in $(seq 1200); do
      ok=1; while read -r c; do g=${c#*STW_GATE=}; g=${g%% *}; [ -e "$g.ready" ] || ok=0; done < "$1"
      [ $ok = 1 ] && break; sleep 0.1
    done' _ "$f" &
  LP=$!; wait $LP
done
SMI="nvidia-smi --query-gpu=pstate,clocks.gr,utilization.gpu --format=csv,noheader,nounits -lms 100"
tools/gpu-lock $L timeout "${CAP:-55}" bash -c '
  date +%s > $OUT/t0; '"$SMI"' > $OUT/smi.csv & S=$!
  i=0; mapfile -t P < $OUT/pids
  while read -r c; do g=${c#*STW_GATE=}; g=${g%% *}; touch $g.go
    for k in $(seq 100); do kill -0 ${P[$i]} 2>/dev/null || break; sleep 0.1; done; i=$((i+1))
  done < $OUT/cmds; kill $S; date +%s > $OUT/t1' 2>/dev/null
echo "held $(( $(cat "$OUT/t1") - $(cat "$OUT/t0") )) s"
python3 bench/swarm_perf.py "$OUT"
