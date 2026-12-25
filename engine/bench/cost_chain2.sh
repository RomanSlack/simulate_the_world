#!/bin/bash
# One waiting call on the pod: tests and app in one build slot, without the sccache daemon (it runs at nice 15 and starves), then tests, renders, table.
S=/root/l2/l2slot; O=/root/cl-out2; mkdir -p $O; export RUSTC_WRAPPER=; CB="cargo test --release -p stw-lighting-gi --no-run > $O/test-build.log 2>&1; date; cargo build --release -p stw-app > $O/build.log 2>&1"
r=75; while [ $r = 75 ] && [ "$(date -u +%H%M)" -lt 0825 ]; do $S env CARGO_BUILD_JOBS=4 bash -c "echo slot; date; $CB"; r=$?; done
grep -E "^error|-->|Finished" $O/test-build.log $O/build.log | head -30; date
(for t in $(grep -oE '\(/?[^ ]*deps/[^)]*\)' $O/test-build.log | tr -d '()'); do
  tools/gpu-lock --shared timeout 200 env CARGO_MANIFEST_DIR=$PWD/layers/lighting-gi $t --nocapture 2>&1 | grep -E "^test |test result|panicked|pages per bin|error" | tail -25
done) > $O/tests.txt 2>&1 &
[ $r = 0 ] || { wait; cat $O/tests.txt; exit 2; }
V="STW_HZ_HALF=0;STW_LIGHT_SPV=out/spv"
for p in owner-lowsun owner-ground olympus-air; do
  bench/cost_lighting.sh $O "$p|base|$V/base $p|new|$V/new $p|cntbase|$V/cntbase $p|cntnew|$V/cntnew"
  mkdir -p $O/tab-$p; ln -sfn ../$p $O/tab-$p/$p; nice python3 bench/cost_lighting.py $O/tab-$p
done
wait; cat $O/tests.txt
