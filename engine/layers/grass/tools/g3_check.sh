#!/bin/bash
# grass-0003 merge checks on the pod (lead, 2026-12-12):
#  1. owner view without --rivers: this branch vs main, byte-compared stills (main twice,
#     to show the render itself is reproducible);
#  2. grass.place timing at the Big Cottonwood bank with --rivers, main vs branch,
#     interleaved 3 times, each under an exclusive lock with the SM clock sampled.
#   tools/remote layers/grass/tools/g3_check.sh MAIN_BIN
# Both binaries must be built with their sources touched first when worktrees share one
# target dir: path crates get the same artifact names in every worktree, and cargo's mtime
# check then keeps the other worktree's artifacts (seen 2026-12-12). No --clouds: cloud
# frames differ run to run by up to 3 codes.
set -u
MAIN=${1:?main stw binary}; BR=$CARGO_TARGET_DIR/release/stw
O=out/g3; mkdir -p $O
OWN="--headless --no-hud --size 1920x1080 --utc 2012-06-25T21:00 --trees --grass --materials analytic --stand 40.701214,-111.858794,156,2 --warm 90 --shots 0"
for run in main_a main_b branch; do
  B=$BR; case $run in main_*) B=$MAIN ;; esac
  tools/gpu-lock --shared timeout 280 $B $OWN --shots-dir $O/owner_$run > $O/owner_$run.log 2>&1 || tail -3 $O/owner_$run.log
done
for p in main_b branch; do
  if cmp -s $O/owner_main_a/shot-00000.ppm $O/owner_$p/shot-00000.ppm; then echo "owner main_a vs $p: identical"; else echo "owner main_a vs $p: DIFFERENT"; fi
done
python3 - $O <<'PY'
import sys, numpy as np
O = sys.argv[1]
def ppm(p):
    b = open(p, 'rb').read(); parts = b.split(b'\n', 3)
    w, h = map(int, parts[1].split()); return np.frombuffer(parts[3], np.uint8).reshape(h, w, 3).astype(int)
a = ppm(f'{O}/owner_main_a/shot-00000.ppm')
for p in ('main_b', 'branch'):
    d = np.abs(a - ppm(f'{O}/owner_{p}/shot-00000.ppm')).max(axis=2)
    print(f'owner main_a vs {p}: {int((d > 0).sum())} px differ, max {int(d.max())}')
PY
BANK="--headless --no-hud --size 1920x1080 --utc 2012-06-25T21:00 --trees --grass --materials analytic --rivers --stand 40.622750,-111.754933,45,-12 --warm 400 --shots 0 --per-pass"
for r in 1 2 3; do
  for arm in main branch; do
    B=$BR; [ $arm = main ] && B=$MAIN
    tools/gpu-lock timeout 280 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$arm-$r.csv & P=\$!; $B $BANK --shots-dir $O/t_${arm}_$r --stats $O/t-$arm-$r.jsonl > $O/t-$arm-$r.log 2>&1; kill \$P"
  done
done
python3 - $O <<'PY'
import json, sys, numpy as np
O = sys.argv[1]
for arm in ('main', 'branch'):
    for r in (1, 2, 3):
        clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{arm}-{r}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
        fr = [x for x in map(json.loads, open(f'{O}/t-{arm}-{r}.jsonl')) if x.get('type') == 'gpu'][50:]
        g = np.array([x['passes'].get('grass.place', np.nan) for x in fr])
        pk = max(clk); full = 100 * np.mean([c >= 0.9 * pk for c in clk])
        print(f'{arm} run {r}: frames {len(fr)}, peak {pk:.0f} MHz, {full:.0f}% >= 90% | grass.place p50 {np.nanpercentile(g, 50):.4f} p99 {np.nanpercentile(g, 99):.4f} ms')
PY
rm -f $O/*/shot-*.ppm
