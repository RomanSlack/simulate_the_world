#!/bin/bash
# water-lakes-0005 world clock checks (pod: tools/remote bash THIS): build, clippy, the
# default-rate test, lod-pair eye and far with --clock-rate 1, and a rerun of one eye case
# that must give a bit-identical float dump (the clock advances by the path's fixed step).
set -u
export RUSTC_WRAPPER=""
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/workspace/target/wt-lakes}
touch layers/water-lakes/src/pass.rs layers/water-lakes/shaders/lakes.slang apps/stw/src/main.rs apps/stw/src/engine.rs
nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
nice -n 10 cargo clippy --release -p stw-app -p stw-water-lakes --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | head
nice -n 10 cargo test --release -p stw-app --bin stw 2>&1 | grep -E "test result|FAILED|panicked" | head
rm -rf out/lod-pair out/lod-rerun
for set in eye far; do
  python3 layers/water-lakes/tools/lod_pair.py render out/lod-pair $set --quick 2>&1 | grep -v "^rendered" | tail -3
  python3 layers/water-lakes/tools/lod_pair.py score out/lod-pair $set > /dev/null
  python3 -c "import json; r=json.load(open('out/lod-pair/lod_pair_$set.json')); print('$set', r['lakes.lod_radiance_delta']); [print(' ', k, v) for k, v in r['cases'].items()]"
done
LOD_CASES=sun60_w10_tosun python3 layers/water-lakes/tools/lod_pair.py render out/lod-rerun eye --quick > /dev/null 2>&1
for arm in on off; do
  a=$(md5sum out/lod-pair/eye_sun60_w10_tosun_$arm/*.f32 | cut -c1-32); b=$(md5sum out/lod-rerun/eye_sun60_w10_tosun_$arm/*.f32 | cut -c1-32)
  echo "rerun $arm identical: $([ "$a" = "$b" ] && echo yes || echo NO) $a $b"
done
find out/lod-pair out/lod-rerun -name "*.ppm" -delete
