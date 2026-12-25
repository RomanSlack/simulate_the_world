#!/bin/bash
# On the pod: regenerate the test kernel, cirrus probe, crate tests, clippy, then GPU parity if PARITY=1.
export CARGO_BUILD_JOBS=3
T=$CARGO_TARGET_DIR/release/deps
touch layers/clouds/src/*.rs layers/clouds/shaders/*.slang
bash layers/clouds/gen-shaders.sh | tail -1
mkdir -p out && cp layers/clouds/shaders/gen/test_density.spv out/test_density.spv
cargo run --release -p stw-clouds --example cirrus_probe 2>&1 | grep -E "^cover|^error" -A5
STW_SKIP_GPU=1 cargo test --release -p stw-clouds --no-fail-fast -- --nocapture 2>&1 | grep -E "^error|panicked|FAILED|test result|ice path|optical depth|cover 0|lone"
cargo clippy --release -p stw-clouds --all-targets -- -D warnings 2>&1 | tail -3
if [ -n "${PARITY:-}" ]; then
  E=$(cargo test --release -p stw-clouds --test gpu_density --no-run 2>&1 | sed -n 's/.*(\(.*gpu_density-[0-9a-f]*\)).*/\1/p')
  (cd layers/clouds && ../../tools/gpu-lock --shared timeout 200 $E --nocapture) 2>&1 | grep -E "points within|by footprint|^test |panicked"
fi
