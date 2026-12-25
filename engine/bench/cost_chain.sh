#!/bin/bash
# One waiting call on the pod: tests, app build (not before 00:20 local, 07:20 UTC), renders, table.
S=/root/l2/l2slot; O=/root/cl-out1; mkdir -p $O; find layers/lighting-gi apps/stw/src -name '*.rs' -o -name '*.slang' | xargs touch
$S env CARGO_BUILD_JOBS=3 cargo test --release -p stw-lighting-gi --no-run > $O/test-build.log 2>&1; r=$?; tail -25 $O/test-build.log; [ $r = 0 ] || exit 1
for t in $(grep -oE '\(/?[^ ]*deps/[^)]*\)' $O/test-build.log | tr -d '()'); do
  (cd layers/lighting-gi; ../../tools/gpu-lock --shared timeout 200 $t --nocapture 2>&1 | grep -E "^test |test result|panicked|pages per bin|error" | tail -25)
done
until [ "$(date -u +%H%M)" -ge 0720 ]; do sleep 20; done
$S env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app > $O/build.log 2>&1; r=$?; grep -E "^(error|warning: unused)|-->|Finished" $O/build.log | head -20; [ $r = 0 ] || exit 2
V="STW_HZ_HALF=0;STW_LIGHT_SPV=out/spv"; R=""
for p in olympus-air owner-ground owner-lowsun; do R+=" $p|cntbase|$V/cntbase $p|cntnew|$V/cntnew $p|base|$V/base $p|new|$V/new"; done
bench/cost_lighting.sh $O "$R"
nice python3 bench/cost_lighting.py $O
