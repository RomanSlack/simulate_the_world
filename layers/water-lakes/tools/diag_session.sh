#!/bin/bash
# water-lakes diagnosis session (pod: tools/remote bash THIS):
# 1. run-to-run determinism of one eye lod-pair case: pairs of runs per variant, dumps kept
#    and compared (pixels that differ, where, and water-mask counts);
# 2. Utah Lake (water-lakes-0011): the wade view, normal and STW_LAKES_DEBUG=6 (bed minus level).
set -u
export RUSTC_WRAPPER=""
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/workspace/target/wt-lakes}
touch layers/water-lakes/src/pass.rs layers/water-lakes/shaders/lakes.slang apps/stw/src/main.rs
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
rm -rf out/det out/utah
export LOD_CASES=sun60_w10_tosun
for v in base fetch0 taaoff; do
  for k in 1 2; do
    case $v in
      base) python3 layers/water-lakes/tools/lod_pair.py render out/det/$v$k eye --quick > /dev/null 2>&1 ;;
      fetch0) STW_LAKES_FETCH_PX=0 python3 layers/water-lakes/tools/lod_pair.py render out/det/$v$k eye --quick > /dev/null 2>&1 ;;
      taaoff) LOD_ARGS="--taa off" python3 layers/water-lakes/tools/lod_pair.py render out/det/$v$k eye --quick > /dev/null 2>&1 ;;
    esac
  done
done
python3 - <<'PY'
import numpy as np, glob
for v in ('base', 'fetch0', 'taaoff'):
    for arm in ('on', 'off'):
        f = [glob.glob(f'out/det/{v}{k}/eye_*_{arm}/*.f32')[0] for k in (1, 2)]
        t = [np.fromfile(x, '<f4').reshape(540, 960, 8) for x in f]
        n = [np.fromfile(x[:-4] + '.n', '<u4').reshape(540, 960) for x in f]
        r = [x[..., :3].sum(-1) for x in t]
        d = np.abs(r[0] - r[1]) > 1e-6 * np.maximum(np.abs(r[0]), 1e-3)
        rows = np.where(d.any(1))[0]
        print(f'{v:6s} {arm:3s} means {r[0].mean():.7f} {r[1].mean():.7f}  px differ {d.mean():.4f}  n differ {(n[0] != n[1]).mean():.5f}  n max {n[0].max()} {n[1].max()}  diff rows {rows.min() if len(rows) else None}..{rows.max() if len(rows) else None}')
PY
for m in 0 6; do
  STW_LAKES_DEBUG=$m STW_LAKES_WAVES=0 tools/gpu-lock --shared timeout 280 nice -n 19 $CARGO_TARGET_DIR/release/stw --headless --no-hud --size 1280x720 --utc 2026-06-21T19:00 \
    --shots-dir out/utah/dbg$m --shots 0 --warm 90 --eye 3 --stand 40.30,-111.83,150,-5 2>&1 | grep -E "lakes from|WARN|panick" || true
done
ls out/utah/*
