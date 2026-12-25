#!/bin/bash
# One round on the pod (tools/remote env ROUND=N bench/haze_run.sh): build, photo views, two views
# without photo, then the crate's tests. PNG and PPM stay in /root/haze-*, small JPGs come back.
export CARGO_BUILD_JOBS=3
O=/root/haze-out/${ROUND:?}; L=out/haze-$ROUND; mkdir -p "$O" "$L"
/root/l2/l2slot cargo build --release -p stw-app > "$L/build.txt" 2>&1 || { echo "build failed"; grep -A8 '^error' "$L/build.txt" | head -40; exit 1; }
( /root/l2/l2slot cargo test -p stw-atmosphere --no-run > "$L/test-build.txt" 2>&1
  STW_SKIP_GPU=1 cargo test -p stw-atmosphere --lib --tests -- --nocapture > "$L/test.txt" 2>&1; echo "CPU tests exit $?"; grep -E "^test result|FAILED|panicked" "$L/test.txt" | head -20 ) &
# photo views: column of the views file with the old profile, then a column that gives the measured
# ground haze (scout-haze: 37, 24, 12 per Mm) with 10.7 per Mm at AOD 0.05
for v in "vv014 0.056" "vv001 0.173" "vv009 0.112"; do set -- $v
  bench/haze.sh one "$O" $1 old STW_HAZE_STIRRED=0
  bench/haze.sh one "$O" $1 stirred STW_NOOP=1 --aod $2
  bench/haze.sh one "$O" $1 layer STW_HAZE_LAYER=1 --aod $2
done
for v in dawnvalley lowsun; do bench/haze.sh one "$O" $v stirred STW_NOOP=1; bench/haze.sh one "$O" $v layer STW_HAZE_LAYER=1; done
cp "$O"/*.jpg "$L/"; wait
tools/gpu-lock --shared timeout 280 cargo test -p stw-atmosphere --lib --tests > "$L/test-gpu.txt" 2>&1; echo "GPU tests exit $?"; grep -E "^test result|FAILED|panicked" "$L/test-gpu.txt" | head -20
