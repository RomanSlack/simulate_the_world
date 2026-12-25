#!/bin/bash
# Before the merge (ADR 0184), on the pod: all tests of the crate, clippy, and eight views of the
# default picture against BASE, a tree without this change (its own target folder), for the finer
# density table. tools/remote env ROUND=N BASE=/root/wt/.. bench/haze_check.sh
export CARGO_BUILD_JOBS=3
O=/root/haze-out/${ROUND:?}; L=out/haze-$ROUND; mkdir -p "$O" "$L"; T=$CARGO_TARGET_DIR
/root/l2/l2slot cargo test -p stw-atmosphere --no-run > "$L/test-build.txt" 2>&1 || { echo "tests do not build"; grep -A8 '^error' "$L/test-build.txt" | head -30; }
( for t in --lib "--test distance" "--test cpu" "--test orbit" "--test sky" "--test irradiance" "--test aerial" "--test gpu"; do
    tools/gpu-lock --shared timeout 290 cargo test -p stw-atmosphere $t > "$L/test${t// /}.txt" 2>&1; echo "test $t exit $? $(grep -E '^test result' "$L/test${t// /}.txt" | cut -c1-60)"
  done ) &
/root/l2/l2slot cargo build --release -p stw-app > "$L/build.txt" 2>&1; echo "build exit $?"
( cd "${BASE:?}" && CARGO_TARGET_DIR=$T-base /root/l2/l2slot cargo build --release -p stw-app ) > "$L/build-base.txt" 2>&1; echo "base build exit $?"
for v in orbit winter dawn dawnvalley lowsun vv014 vv001 vv009; do
  ( cd "$BASE" && CARGO_TARGET_DIR=$T-base EXT=png bench/haze.sh one "$O" $v base STW_NOOP=1 )
  EXT=png bench/haze.sh one "$O" $v fine STW_NOOP=1
done
( cd "$BASE" && CARGO_TARGET_DIR=$T-base EXT=png bench/haze.sh one "$O" vv014 baseagain STW_NOOP=1 )
for v in orbit winter; do EXT=png bench/haze.sh one "$O" $v layer STW_HAZE_LAYER=1; done
python3 - "$O" <<'P' | tee "$L/diff.txt"
import sys, os, numpy as np
from PIL import Image
O = sys.argv[1]
im = lambda n: np.asarray(Image.open(f"{O}/{n}.png").convert("RGB"), int)
pairs = [(v + "-base", v + "-fine") for v in "orbit winter dawn dawnvalley lowsun vv014 vv001 vv009".split()]
for a, b in pairs + [("vv014-base", "vv014-baseagain"), ("orbit-fine", "orbit-layer"), ("winter-fine", "winter-layer")]:
    if os.path.exists(f"{O}/{a}.png") and os.path.exists(f"{O}/{b}.png"):
        d = np.abs(im(a) - im(b))
        print(f"{a} {b}: mean {d.mean():.4f} of 255, p99.9 {np.percentile(d, 99.9):.0f}, max {d.max()}, mean colour {im(a).mean((0, 1)).round(2)} {im(b).mean((0, 1)).round(2)}")
for n in "orbit-fine orbit-layer winter-fine winter-layer".split():
    if os.path.exists(f"{O}/{n}.png"):
        Image.open(f"{O}/{n}.png").convert("RGB").save(f"{O}/{n}.jpg", quality=90)
P
cp "$O"/*.jpg "$L/"; wait
/root/l2/l2slot cargo clippy -p stw-atmosphere -p stw-app --all-targets -- -D warnings > "$L/clippy.txt" 2>&1; echo "clippy exit $?"; grep -E '^(error|warning)' -A5 "$L/clippy.txt" | head -30
