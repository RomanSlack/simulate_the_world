#!/bin/bash
# snow-ice-0002 merge checks on the pod (lead, 2026-12-12): without --snow the branch must
# render the summer views like main (the resolve and grass changes touch every frame).
#   1. builds this branch, then main's versions of the changed files (out/snow/mainsrc,
#      exported locally with git show origin/main:FILE), then restores the branch;
#   2. owner view (2012-06-25T21:00, grass, trees, forest, rock) and vv014 (its photo pose):
#      main twice (run-to-run noise) and the branch, byte and pixel compared;
#   3. orbit_shots_check.py on the branch binary.
#   tools/remote bench/snow/merge_check.sh   (rebase on origin/main first: main's files must build
#   against this tree; a failed build stops the check instead of comparing branch to branch)
set -u
O=out/snow/mc; mkdir -p $O/branchsrc
F=${FILES:-"apps/stw/shaders/app.slang apps/stw/src/engine.rs layers/grass/shaders/grass.slang layers/grass/src/lib.rs layers/snow-ice/shaders/snow.slang layers/snow-ice/src/lib.rs layers/snow-ice/src/pass.rs layers/snow-ice/tests/cover.rs"}
BR=$CARGO_TARGET_DIR/release/stw
touch $F; cargo build --release -p stw-app > $O/build_branch.log 2>&1 || { grep -E "^error" -A8 $O/build_branch.log; exit 1; }; cp $BR $O/stw_branch
for f in $F; do mkdir -p $O/branchsrc/$(dirname $f); cp $f $O/branchsrc/$f; cp out/snow/mainsrc/$f $f; touch $f; done
cargo build --release -p stw-app > $O/build_main.log 2>&1 || { grep -E "^error" -A8 $O/build_main.log; for f in $F; do cp $O/branchsrc/$f $f; touch $f; done; exit 1; }; cp $BR $O/stw_main
for f in $F; do cp $O/branchsrc/$f $f; touch $f; done
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
OWN="--headless --no-hud --size 1920x1080 --utc 2012-06-25T21:00 --trees --grass --forest --rock --materials analytic --stand 40.701214,-111.858794,156,2 --warm 400 --shots 0"
VV=$(python3 - <<'PY'
import json
v = json.load(open("bench/mountains/views.json"))["vv014"]; p = v["pose"]; W, H = v["size"]
print(f'--headless --no-hud --materials analytic --trees --forest --rock --warm 400 --shots 0 --stand {p["lat"]:.6f},{p["lon"]:.6f},{p["heading_true"]:.3f},{p["pitch"]:.3f} --eye {p["hag"]:.2f} --fov {p["fov_v_deg"]:.4f} --size {W}x{H} --utc {v["utc"]}' + (f' --aod {v["aod550"]}' if "aod550" in v else ''))
PY
)
for view in ${VIEWS:-owner vv014}; do
  A=$OWN; [ $view = vv014 ] && A=$VV
  for run in main_a main_b branch; do
    B=$O/stw_branch; case $run in main_*) B=$O/stw_main ;; esac
    tools/gpu-lock --shared timeout -k 10 300 $B $A --shots-dir $O/${view}_$run > $O/${view}_$run.log 2>&1 || tail -3 $O/${view}_$run.log
  done
done
python3 - $O <<'PY'
import sys, numpy as np
O = sys.argv[1]
def ppm(p):
    b = open(p, 'rb').read(); parts = b.split(b'\n', 3)
    w, h = map(int, parts[1].split()); return np.frombuffer(parts[3], np.uint8).reshape(h, w, 3).astype(int)
import os
for view in os.environ.get('VIEWS', 'owner vv014').split():
    a = ppm(f'{O}/{view}_main_a/shot-00000.ppm')
    for p in ('main_b', 'branch'):
        d = np.abs(a - ppm(f'{O}/{view}_{p}/shot-00000.ppm')).max(axis=2)
        print(f'{view} main_a vs {p}: {int((d > 0).sum())} px differ, max {int(d.max())} codes')
PY
[ -n "${NO_ORBIT:-}" ] || python3 layers/atmosphere/tools/orbit_shots_check.py $O/orbit --stw $O/stw_branch 2>&1 | tail -12
