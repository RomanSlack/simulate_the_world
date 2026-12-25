#!/bin/bash
# Work per pass (STW_COUNTERS) at swarm poses, 1920x1080, everything on. No timing claims.
# On the pod: STW_REMOTE_WT=/root/wt tools/remote bench/counters.sh OUT_DIR pose... [-- extra stw flags]
# Poses: owner vv014 olympus-air (the ones below). Writes OUT_DIR/<pose>.json and .md.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
poses=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do poses+=("$1"); shift; done; shift || true
P=40.701214,-111.858794
for n in "${poses[@]:-owner}"; do
  case $n in
    owner) at="--stand $P,156,2 --utc 2012-06-25T21:00";;
    olympus-air) at="--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30";;
    vv*) at=$(python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$n'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))");;
    *) echo "unknown pose $n"; exit 2;;
  esac
  STW_COUNTERS=$OUT/$n.json tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --size 1920x1080 --shots 0 --shots-dir "$OUT/$n" \
    --warm "${WARM:-120}" $at --clouds --trees --grass --shrubs --rock --forest --materials analytic "$@" > "$OUT/$n.log" 2>&1 \
    && python3 bench/counters.py "$OUT/$n.json" > "$OUT/$n.md" && echo "ok $n" || { echo "FAIL $n"; tail -3 "$OUT/$n.log"; }
  rm -f "$OUT/$n"/*.ppm
done
