#!/bin/bash
# Low sun views for the long shadow field (ADR 0170). Runs on the pod, app already built.
# Usage: tools/remote bench/lowsun_set.sh OUT "name name ..." [extra stw flags...]; env passes through.
# At most two renders at a time, one process per view, shared GPU lock. Writes OUT/<name>.jpg.
set -uo pipefail
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); names=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
flags() {
  case $1 in
    owner-lowsun) echo "--stand $P,120,4 --utc 2012-06-26T02:00 $FULL" ;;
    trees-lowsun) echo "--stand $P,200,1 --fov 15 --utc 2012-06-26T02:00 $FULL" ;;
    floor-lowsun) echo "--stand $P,200,-7 --eye 45 --fov 45 --utc 2012-06-26T02:00 $FULL" ;;
    hills-lowsun) echo "--stand 40.7050,-111.8050,70,-6 --eye 120 --fov 45 --utc 2012-06-26T02:00 $FULL" ;;
    vv014-low) echo "--stand 40.684627,-111.797970,145.630,14.640 --eye 5 --fov 16.2 --size 1920x1285 --utc 2008-06-12T01:55 --aod 0.07 --trees --forest --rock --shrubs --materials analytic" ;;
    vv009) python3 - <<'PY'
import json
v = json.load(open("bench/mountains/views.json"))["vv009"]; p = v["pose"]; W, H = v["size"]
print(f'--stand {p["lat"]:.6f},{p["lon"]:.6f},{p["heading_true"]:.3f},{p["pitch"]:.3f} --eye {p["hag"]:.2f} --fov {p["fov_v_deg"]:.4f} --size {W}x{H} --utc {v["utc"]}'
      + (f' --aod {v["aod550"]}' if "aod550" in v else '') + ' --materials analytic --trees --forest --rock --shrubs')
PY
      ;;
  esac
}
one() {
  local n=$1; shift; local raw=/dev/shm/light-b2/$(date +%s%N)-$n; mkdir -p "$raw" # never deletes: raw frames stay on the pod
  tools/gpu-lock --shared timeout 600 "$BIN" --headless --no-hud --shots 0 --shots-dir "$raw" --warm "${WARM:-120}" $(flags "$n") "$@" > "$raw/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$raw/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$raw/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
}
for n in $names; do
  while [ "$(jobs -rp | wc -l)" -ge 2 ]; do wait -n; done
  one "$n" "$@" &
done
wait
