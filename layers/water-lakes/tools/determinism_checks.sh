#!/bin/bash
# water-lakes-0005 run-to-run determinism (pod: tools/remote bash THIS): build, clippy, then
# one eye lod-pair case rendered three times; the float dumps must be bit-identical.
set -u
export RUSTC_WRAPPER=""
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/workspace/target/wt-lakes}
touch layers/water-lakes/src/pass.rs apps/stw/src/main.rs apps/stw/src/engine.rs
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
nice -n 10 cargo clippy --release -p stw-app -p stw-water-lakes --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | head
rm -rf out/det
for k in 1 2 3; do
  LOD_CASES=${CASE:-sun60_w10_tosun} python3 layers/water-lakes/tools/lod_pair.py render out/det/r$k eye --quick > /dev/null 2>&1
done
for arm in on off; do
  echo "$arm: $(md5sum out/det/r*/eye_*_$arm/*.f32 | cut -c1-32 | sort | uniq -c | tr '\n' ' ')"
done
python3 - <<'PY'
import numpy as np, glob
for arm in ('on', 'off'):
    f = sorted(glob.glob(f'out/det/r*/eye_*_{arm}/*.f32'))
    t = [np.fromfile(x, '<f4').reshape(-1, 8)[:, :3].sum(1) for x in f]
    print(arm, 'mean radiance per run', [round(float(x.mean()), 7) for x in t], 'max |px diff| r2, r3 vs r1', [float(np.abs(x - t[0]).max()) for x in t[1:]])
PY
rm -rf out/det
