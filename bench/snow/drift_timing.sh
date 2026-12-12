#!/bin/bash
# snow-ice-0006 drift timing (lead, 2026-12-12): snow_ice.cover per pass with the drift map on
# and off (STW_SNOW_DRIFT=0), interleaved twice, each run under an exclusive lock with the SM
# clock sampled every 100 ms. The bake runs once per grass anchor inside snow_ice.cover: the
# max early frame shows it.
#   tools/remote bench/snow/drift_timing.sh
set -u
O=out/snow/timing; mkdir -p $O
cargo build --release -p stw-app 2>&1 | grep -E "^error" -A6
B=$CARGO_TARGET_DIR/release/stw
V="--headless --no-hud --materials analytic --forest --rock --trees --grass --snow --taa on --warm 400 --shots 0 --eye 2 --size 1920x1080 --stand 40.701214,-111.858794,205,-15 --utc 2013-02-01T15:30 --wb d65 --exif 8,0.008,100 --per-pass"
for r in 1 2; do for arm in on off; do
  E=""; [ $arm = off ] && E="STW_SNOW_DRIFT=0"
  tools/gpu-lock timeout 280 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$arm-$r.csv & P=\$!; env $E $B $V --shots-dir $O/s_${arm}_$r --stats $O/t-$arm-$r.jsonl > $O/t-$arm-$r.log 2>&1; kill \$P"
done; done
python3 - $O <<'PY'
import json, sys, numpy as np
O = sys.argv[1]
for arm in ('on', 'off'):
    for r in (1, 2):
        clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{arm}-{r}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
        fr = [x for x in map(json.loads, open(f'{O}/t-{arm}-{r}.jsonl')) if x.get('type') == 'gpu']
        g = np.array([x['passes'].get('snow_ice.cover', np.nan) for x in fr])
        gp = np.array([x['passes'].get('grass.place', np.nan) for x in fr])
        pk = max(clk); full = 100 * np.mean([c >= 0.9 * pk for c in clk])
        print(f'{arm} run {r}: frames {len(fr)}, peak {pk:.0f} MHz, {full:.0f}% >= 90% | snow_ice.cover p50 {np.nanpercentile(g[50:], 50):.4f} p99 {np.nanpercentile(g[50:], 99):.4f} ms, max of frames 0-20 {np.nanmax(g[:20]):.3f} (frame {int(np.nanargmax(g[:20]))}) | grass.place p50 {np.nanpercentile(gp[50:], 50):.4f}')
PY
rm -f $O/*/shot-*.ppm
