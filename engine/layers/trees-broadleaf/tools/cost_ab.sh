#!/bin/bash
# Before and after of the broadleaf cost cuts from one binary (pod, shared runs, indicative):
#   layers/trees-broadleaf/tools/cost_ab.sh OUT "VIEWS" "CUTS..." [stw flags]
# OUT: a new folder outside the worktree. CUTS: values of STW_TREE_CUTS; repeat 0 (as 0b) for the noise of two equal runs.
set -uo pipefail
OUT=$1 VIEWS=$2 CUTS=$3; shift 3
for v in $VIEWS; do
  for c in $CUTS; do
    STW_TREE_CUTS=${c%b} "$(dirname "$0")/cost_set.sh" "$OUT/$c" "$v" --exif "${EXIF:-8,0.004,100}" "$@"
  done
done
nice python3 - "$OUT" "$VIEWS" "$CUTS" <<'P'
import sys, json, glob
import numpy as np
from PIL import Image
out, views, cuts = sys.argv[1], sys.argv[2].split(), sys.argv[3].split()
for v in views:
    base = None
    for c in cuts:
        try:
            a = np.asarray(Image.open(f'{out}/{c}/{v}.png').convert('RGB')).astype(float)
            g = json.load(open(f'{out}/{c}/raw/{v}/stats.summary.json'))
        except Exception as e:
            print(v, c, 'missing', e); continue
        base = a if base is None else base
        d = np.abs(a - base)
        t = {k.split('.')[-1]: (round(x['p50'], 3), round(x['p99'], 2)) for k, x in g['groups'].items() if 'trees_broadleaf' in k}
        print(f"{v} cuts {c}: mean {a.mean():.2f} diff to first: mean {d.mean():.3f} p99.9 {np.percentile(d, 99.9):.0f} max {d.max():.0f} | ms p50,p99 {t} gpu {g['gpu_ms_total']['p50']:.2f} frame {g['frame_ms']['p50']:.1f}")
P
grep -h "COUNT\|instances\|archetypes" "$OUT"/*/raw/*/log.txt | sort | uniq -c | head -"${LINES_MAX:-60}"
