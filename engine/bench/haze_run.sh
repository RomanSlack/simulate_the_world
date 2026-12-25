#!/bin/bash
# One round on the pod (tools/remote bench/haze_run.sh): unit tests, build, renders, analysis.
# PNGs and PPMs stay in /root/haze-out and /root/haze-raw, only small JPGs and text come back.
export RUSTUP_HOME=/root/haze-rustup CARGO_BUILD_JOBS=3
O=/root/haze-out/${ROUND:?}; L=out/haze-$ROUND; mkdir -p "$O" "$L"
/root/l2/l2slot cargo test -p stw-atmosphere --lib -- --nocapture > "$L/test.txt" 2>&1; echo "tests exit $?"
/root/l2/l2slot cargo build --release -p stw-app > "$L/build.txt" 2>&1 || { echo "build failed"; grep -A8 '^error' "$L/build.txt" | head -40; exit 1; }
for v in lowsun dawnvalley dawn; do bench/haze.sh ab "$O" $v; cp "$O/$v"-*.jpg "$L/"; done
bench/haze.sh split "$O" vv014 14.0; bench/haze.sh split "$O" vv001 13.8; bench/haze.sh ab "$O" vv001; cp "$O"/vv001-before.jpg "$O"/vv001-layer.jpg "$L/"
STW_DATA=/root/haze-data nice python3 bench/haze_split.py "$O" vv014 vv001 > "$L/split.txt" 2>&1; echo "analysis exit $?"
