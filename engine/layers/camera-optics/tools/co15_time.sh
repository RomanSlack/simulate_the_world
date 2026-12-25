#!/bin/bash
# camera-optics-0015: GPU cost of the photo signature and the photo look. Live engine, The Dive frames
# 3400-3800 at 1920x1080 with --per-pass, clean camera vs photo signature (default) vs --look photo, interleaved, each run under
# an exclusive tools/gpu-lock with SM clocks sampled every 100 ms (trust a run only when
# most samples sit near the peak clock). Prints p50/p99 of camera_optics.finish and of all
# camera_optics passes.
#   tools/remote layers/camera-optics/tools/co15_time.sh BIN [runs, default 2]
set -u
B=${1:?stw binary}; RUNS=${2:-2}
O=out/co15-time
mkdir -p $O
for r in $(seq 1 "$RUNS"); do
  for cfg in clean default photo; do
    X=""; [ $cfg = clean ] && X="--clean-camera"; [ $cfg = photo ] && X="--look photo"
    tools/gpu-lock timeout 280 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$cfg-$r.csv & P=\$!; $B --headless --no-hud --path dive-orbit-to-summit --frames 3400:3800 --size 1920x1080 --materials analytic --per-pass $X --stats $O/$cfg-$r.jsonl > $O/$cfg-$r.log 2>&1; kill \$P"
  done
done
nvidia-smi --query-gpu=name --format=csv,noheader
python3 - "$O" "$RUNS" <<'PY'
import json, sys, numpy as np
O, R = sys.argv[1], int(sys.argv[2])
for cfg in ('clean', 'default', 'photo'):
    for r in range(1, R + 1):
        clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{cfg}-{r}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
        fr = [x for x in map(json.loads, open(f'{O}/{cfg}-{r}.jsonl')) if x.get('type') == 'gpu'][20:]
        fin = np.array([x['passes'].get('camera_optics.finish', np.nan) for x in fr])
        co = np.array([sum(v for k, v in x['passes'].items() if k.startswith('camera_optics')) for x in fr])
        pk = max(clk) if clk else 0
        full = 100.0 * np.mean([c >= 0.9 * pk for c in clk]) if clk else 0
        print(f'{cfg} run {r}: frames {len(fr)}, peak SM {pk:.0f} MHz, {full:.0f}% samples >= 90% peak | '
              f'finish p50 {np.nanpercentile(fin, 50):.4f} p99 {np.nanpercentile(fin, 99):.4f} ms | '
              f'camera_optics p50 {np.percentile(co, 50):.4f} p99 {np.percentile(co, 99):.4f} ms')
PY
