#!/bin/bash
# Before the merge (ADR 0184), on the pod: the default picture and the layer in eight views, all
# tests of the crate, clippy, then (if BASE is set) the default against BASE, a tree without this change (its own
# target folder), for the finer density table.
#   tools/remote env ROUND=N BASE=/root/wt/.. bench/haze_check.sh
export CARGO_BUILD_JOBS=3 EXT=png
O=/root/haze-out/${ROUND:?}; L=out/haze-$ROUND; mkdir -p "$O" "$L"; T=$CARGO_TARGET_DIR
VIEWS="dawnvalley lowsun vv014 winter orbit dawn vv001 vv009"
slot=/root/l2/l2slot
$slot cargo build --release -p stw-app > "$L/build.txt" 2>&1; r=$?; echo "build exit $r"; [ $r = 0 ] || { grep -A8 '^error' "$L/build.txt" | head -30; exit 1; }
( for v in $VIEWS; do for k in "fine STW_NOOP=1" "layer STW_HAZE_LAYER=1"; do bench/haze.sh one "$O" $v $k; done; done
  python3 -c "
import glob
from PIL import Image
for f in glob.glob('$O/*.png'): Image.open(f).convert('RGB').save('$L/' + f.split('/')[-1][:-3] + 'jpg', quality=90)" ) &
$slot cargo test -p stw-atmosphere --no-run > "$L/test-build.txt" 2>&1; echo "test build exit $?"; grep -A8 '^error' "$L/test-build.txt" | head -30
for t in "--lib" "--test distance" "--test cpu" "--test orbit" "--test sky" "--test irradiance" "--test aerial" "--test gpu"; do
  tools/gpu-lock --shared timeout 290 cargo test -p stw-atmosphere $t -- --nocapture > "$L/test${t// /}.txt" 2>&1; echo "test $t exit $? $(grep -E '^test result' "$L/test${t// /}.txt" | cut -c1-60)"
done
$slot cargo clippy -p stw-atmosphere -p stw-app --all-targets -- -D warnings > "$L/clippy.txt" 2>&1; echo "clippy exit $?"; grep -E '^(error|warning)' -A5 "$L/clippy.txt" | head -30
r=1; [ -n "${BASE:-}" ] && { ( cd "$BASE" && CARGO_TARGET_DIR=$T-base $slot cargo build --release -p stw-app ) > "$L/build-base.txt" 2>&1; r=$?; echo "base build exit $r"; }; wait
[ $r = 0 ] && for v in $VIEWS; do ( cd "$BASE" && CARGO_TARGET_DIR=$T-base bench/haze.sh one "$O" $v base STW_NOOP=1 ); done
python3 - "$O" $VIEWS <<'P' | tee "$L/diff.txt"
import sys, os, numpy as np
from PIL import Image
O, *views = sys.argv[1:]
im = lambda n: np.asarray(Image.open(f"{O}/{n}.png").convert("RGB"), int)
for v in views:
    for a, b in ((v + "-base", v + "-fine"), (v + "-fine", v + "-layer")):
        if os.path.exists(f"{O}/{a}.png") and os.path.exists(f"{O}/{b}.png"):
            d = np.abs(im(a) - im(b))
            print(f"{a} {b}: mean {d.mean():.4f} of 255, p99.9 {np.percentile(d, 99.9):.0f}, max {d.max()}, mean colour {im(a).mean((0, 1)).round(2)} {im(b).mean((0, 1)).round(2)}")
P
