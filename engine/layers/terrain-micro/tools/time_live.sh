#!/bin/bash
# Live-engine timing of terrain_micro, micro off vs on, The Dive frames 3400-5300 at
# 1920x1080 (terrain-micro-0005; for the ADR 0017 ground-detail line). Self-contained:
#   layers/terrain-micro/tools/time_live.sh [runs, default 3]
# Builds outside the lock (nice 19, 4 jobs), then runs off/on interleaved, each run under
# an exclusive tools/gpu-lock with SM clocks sampled every 100 ms, and prints p50/p99 of
# the whole-frame GPU time and the terrain_micro passes, with the share of clock samples
# at >= 90% of the run's peak (trust a run only when that share is high). Outputs in out/terrain-micro-time/ (small jsonl + csv).
set -u
cd "$(dirname "$0")/../../.."
RUNS=${1:-3}
O=out/terrain-micro-time
mkdir -p $O
nice -n 19 env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished" | tail -1
B=${CARGO_TARGET_DIR:-target}/release/stw
for r in $(seq 1 $RUNS); do
  for cfg in off on; do
    X="--materials analytic"; [ $cfg = on ] && X="--micro --materials analytic"
    tools/gpu-lock timeout 290 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$cfg-$r.csv & P=\$!; nice -n 19 $B --headless --no-hud --path dive-orbit-to-summit --frames 3400:5300 --size 1920x1080 $X --stats $O/$cfg-$r.jsonl > /dev/null 2>&1; kill \$P"
  done
done
nvidia-smi --query-gpu=name --format=csv,noheader
python3 - "$O" "$RUNS" <<'PY'
import json, sys, numpy as np
O, R = sys.argv[1], int(sys.argv[2])
for cfg in ('off', 'on'):
    for r in range(1, R + 1):
        clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{cfg}-{r}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
        fr = [json.loads(l) for l in open(f'{O}/{cfg}-{r}.jsonl')]
        fr = [x for x in fr if x.get('type') == 'gpu']
        tot = np.array([x['gpu_ms_total'] for x in fr])
        mic = np.array([sum(v for k, v in x['passes'].items() if k.startswith('terrain_micro')) for x in fr])
        pk = max(clk) if clk else 0
        full = 100.0 * np.mean([c >= 0.9 * pk for c in clk]) if clk else 0
        print(f'{cfg} run {r}: frames {len(fr)}, peak SM clock {pk:.0f} MHz, {full:.0f}% of samples at >= 90% of peak | '
              f'frame GPU p50 {np.percentile(tot,50):.2f} p99 {np.percentile(tot,99):.2f} ms | terrain_micro p50 {np.percentile(mic,50):.2f} p99 {np.percentile(mic,99):.2f} ms')
PY
