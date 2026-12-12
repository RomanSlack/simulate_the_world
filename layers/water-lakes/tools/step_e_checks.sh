#!/bin/bash
# water-lakes-0005 step E checks (glint over explicit + residual slopes) (pod: tools/remote bash THIS):
# 1. exclusive timing, 1920x1080, clocks sampled: owner view (tools/valley-view-live
#    defaults) and the Gilbert Bay eye view, 600 frames each;
# 2. lod-pair eye and far sets, scored from the lakes pass's float dump (STW_LAKES_TERMS).
set -u
export RUSTC_WRAPPER=""
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/workspace/target/wt-lakes}
STW=$CARGO_TARGET_DIR/release/stw
touch layers/water-lakes/src/pass.rs layers/water-lakes/shaders/lakes.slang
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
nice -n 10 cargo clippy --release -p stw-app -p stw-water-lakes --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | head
O=out/stepe; rm -rf $O; mkdir -p $O
run_t() { # name args...
  local n=$1; shift
  tools/gpu-lock bash -c "nvidia-smi --query-gpu=clocks.sm,pstate --format=csv,noheader -lms 100 > $O/smi_$n.csv & S=\$!; timeout 280 nice -n 0 $STW --headless --no-hud --size 1920x1080 $* --warm 600 --shots 0 --shots-dir $O/shot_$n --stats $O/stats_$n.jsonl > /dev/null 2> $O/log_$n.txt; kill \$S"
}
# owner view: no lake within 17 km, unchanged path
# run_t owner --clouds --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00
run_t gsl --utc 2026-06-21T19:00 --eye 3 --stand 40.95,-112.35,150,-5
python3 - <<'PY'
import json, numpy as np
for n in ['gsl']:
    S=json.load(open(f'out/stepe/stats_{n}.summary.json'))
    smi=[l.strip().split(',') for l in open(f'out/stepe/smi_{n}.csv') if ',' in l]
    clk=[int(a.split()[0]) for a,b in smi if 'P0' in b]
    print(n, 'gpu frames', S['gpu_frames'], 'P0 samples', len(clk), 'of', len(smi), 'sm MHz min/median', min(clk) if clk else None, int(np.median(clk)) if clk else None, 'gpu_ms_total', S['gpu_ms_total'])
    for k,v in S['groups'].items():
        if 'water' in k: print('  %-16s p50 %.4f p99 %.4f max %.4f'%(k, v['p50'], v['p99'], v['max']))
PY
rm -rf out/lod-pair
for set in eye far; do
  python3 layers/water-lakes/tools/lod_pair.py render out/lod-pair $set --quick > /dev/null 2>&1
  python3 layers/water-lakes/tools/lod_pair.py score out/lod-pair $set > /dev/null
  python3 -c "import json; r=json.load(open('out/lod-pair/lod_pair_$set.json')); print('$set', r['lakes.lod_radiance_delta']); [print(' ', k, v) for k, v in r['cases'].items()]"
done
find $O out/lod-pair -name "*.ppm" -delete
