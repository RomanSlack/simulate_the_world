#!/bin/bash
# The broadleaf passes alone, by STW_TREE_CUTS (pod, tests compiled before): tools/cost_bench.sh OUT "CUTS..."
# 0b is a second run of 0, for the noise: it does not parse, so the default (0) holds.
# OUT: a new folder outside the worktree. Times (shared runs, indicative) and differences to the first of CUTS.
set -uo pipefail
export CB_OUT=$1 STW_ASPEN=${STW_ASPEN:-1}
B=$(ls -t "$CARGO_TARGET_DIR"/release/deps/cost_bench-* | grep -v '\.d$' | head -1)
L=$(dirname "$0")/../../../tools/gpu-lock
for round in 1 2; do for c in $2; do STW_TREE_CUTS=$c "$L" --shared timeout 200 "$B" --ignored --nocapture 2>&1 | grep -E "BENCH|panicked|rror"; done; done
nice python3 - "$1" $2 <<'P'
import sys, numpy as np
from PIL import Image
out, cuts = sys.argv[1], sys.argv[2:]
tone = lambda a: 255 * np.clip(a / 0.35, 0, 1) ** (1 / 2.2)
box = lambda a, n: a[:a.shape[0] // n * n, :a.shape[1] // n * n].reshape(a.shape[0] // n, n, a.shape[1] // n, n, -1).mean((1, 3))
for v in ['backlit', 'olympus', 'grove', 'above']:
    base = None
    for c in cuts:
        try:
            s = np.fromfile(f'{out}/{c}/{v}.surface', np.float16).reshape(1080, 1920, 4).astype(np.float32)
            z = np.fromfile(f'{out}/{c}/{v}.sun', np.float32).reshape(2048, 2048)
        except Exception as e:
            print(v, c, e); continue
        t = tone(s[..., :3])
        Image.fromarray(t.astype(np.uint8)).save(f'{out}/{v}-{c}.png')
        base = (t, z) if base is None else base
        d = np.abs(t - base[0]).max(-1)
        d4 = np.abs(box(t, 4) - box(base[0], 4)).max(-1)
        on, on0 = z > 0, base[1] > 0
        print(f'DIFF {v} cuts {c}: pixels changed {100 * (d > 0).mean():.3f}% mean {d.mean():.4f} max {d.max():.0f}; 4x4 mean {d4.mean():.4f} p99.9 {np.percentile(d4, 99.9):.1f}; level {t.mean():.3f}'
              f' | sun map covered {100 * on.mean():.3f}% texels changed {100 * (z != base[1]).mean():.3f}% cover changed {100 * (on != on0).mean():.3f}% depth change over 0.3 m {100 * (np.abs(z - base[1])[on & on0] * 1024 > 0.3).mean() if (on & on0).any() else 0:.2f}%')
P
