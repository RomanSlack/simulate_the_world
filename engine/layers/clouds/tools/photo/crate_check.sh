#!/bin/bash
# On the pod: regenerate the test kernel, crate tests of clouds and camera-optics, clippy, then GPU parity if PARITY=1.
export CARGO_BUILD_JOBS=4
touch layers/clouds/src/*.rs layers/clouds/shaders/*.slang
bash layers/clouds/gen-shaders.sh | tail -1
STW_SKIP_GPU=1 cargo test --release -p stw-clouds -p stw-camera-optics --no-fail-fast 2>&1 | grep -E "^error|panicked|FAILED|test result|Running" | sed 's/finished in.*//'
cargo clippy --release -p stw-clouds -p stw-camera-optics --all-targets -- -D warnings 2>&1 | grep -E "^error|Finished" -A6 | tail -12
if [ -n "${PARITY:-}" ]; then
  E=$(cargo test --release -p stw-clouds --test gpu_density --no-run 2>&1 | sed -n 's/.*(\(.*gpu_density-[0-9a-f]*\)).*/\1/p')
  (cd layers/clouds && ../../tools/gpu-lock --shared timeout 200 $E --nocapture) 2>&1 | grep -E "points within|by footprint|^test |panicked"
fi
for t in inner_light; do
  E=$(cargo test --release -p stw-clouds --test $t --no-run 2>&1 | sed -n 's/.*(\(.*'$t'-[0-9a-f]*\)).*/\1/p')
  (cd layers/clouds && ../../tools/gpu-lock --shared timeout 200 $E) 2>&1 | grep -E "^test |panicked"
done
