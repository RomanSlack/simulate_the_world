#!/bin/bash
# water-rivers-0004 on the pod, one session: build, CPU vs GPU coverage probe, live-engine
# A/B stills (rivers off / on / coverage debug) at three views, then the rivers GPU time at
# the close view (exclusive lock, SM clock sampled every 100 ms).
#   STW_PUSH_DATA="derived/water-rivers/bake" tools/remote layers/water-rivers/tools/river_shots.sh
# Each engine run is one short lock hold with a timeout. SKIP="build probe shots time" skips steps.
set -u
O=out/rivers
mkdir -p $O
B=$CARGO_TARGET_DIR/release
SIZE=${SIZE:-1920x1080}
UTC=${UTC:-2012-06-25T21:00}
COMMON="--headless --no-hud --size $SIZE --utc $UTC --trees --grass --materials analytic"
skip() { case " ${SKIP:-} " in *" $1 "*) return 0 ;; esac; return 1; }
if ! skip build; then
  nice -n 10 cargo build --release -p stw-app -p stw-water-rivers 2>&1 | grep -E "^(error|warning: unused)|Finished" | tail -5
fi
if ! skip probe; then
  tools/gpu-lock --shared timeout 120 $B/rivers-probe | tee $O/probe.json
  tools/gpu-lock --shared timeout 120 $B/rivers-probe --camera 40.6700,-111.8300,1500 | tee $O/probe_far.json
fi
# views: name, warm frames, --stand args (and extra flags)
VIEWS=(
  "owner|90|--stand 40.701214,-111.858794,156,2"
  "b4_bank|90|--stand 40.622750,-111.754933,45,-12"
  "b3_above|90|--stand 40.622750,-111.754933,45,-40 --eye 60"
)
if ! skip shots; then
  for v in "${VIEWS[@]}"; do
    IFS='|' read -r name warm args <<< "$v"
    for arm in off on debug; do
      X=""; E=""
      [ $arm != off ] && X=--rivers
      [ $arm = debug ] && E=STW_RIVERS_DEBUG=1
      env $E tools/gpu-lock --shared timeout 280 nice -n 5 $B/stw $COMMON $X $args --warm $warm --shots 0 --shots-dir $O/${name}_$arm \
        > $O/${name}_$arm.log 2>&1
      grep -E "rivers from|WARN|panick" $O/${name}_$arm.log | head -3
    done
  done
fi
if ! skip time; then
  for arm in off on; do
    X=""; [ $arm = on ] && X=--rivers
    tools/gpu-lock timeout 280 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$arm.csv & P=\$!; $B/stw $COMMON $X --stand 40.622750,-111.754933,45,-12 --warm 400 --shots 0 --shots-dir $O/time_$arm --per-pass --stats $O/time-$arm.jsonl > $O/time-$arm.log 2>&1; kill \$P"
  done
  nvidia-smi --query-gpu=name --format=csv,noheader
  python3 - "$O" <<'PY'
import json, sys, numpy as np
O = sys.argv[1]
for arm in ('off', 'on'):
    clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{arm}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
    fr = [x for x in map(json.loads, open(f'{O}/time-{arm}.jsonl')) if x.get('type') == 'gpu'][50:]
    riv = np.array([x['passes'].get('water.rivers', np.nan) for x in fr])
    tot = np.array([sum(x['passes'].values()) for x in fr])
    pk = max(clk) if clk else 0
    full = 100.0 * np.mean([c >= 0.9 * pk for c in clk]) if clk else 0
    r = f'water.rivers p50 {np.nanpercentile(riv, 50):.4f} p99 {np.nanpercentile(riv, 99):.4f} ms' if np.isfinite(riv).any() else 'no water.rivers'
    print(f'{arm}: frames {len(fr)}, peak SM {pk:.0f} MHz, {full:.0f}% samples >= 90% peak | {r} | all passes p50 {np.percentile(tot, 50):.3f} p99 {np.percentile(tot, 99):.3f} ms')
PY
fi
