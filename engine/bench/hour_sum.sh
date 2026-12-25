#!/bin/bash
# lane hour-sum, on the pod: check, CPU table of all hours, GPU test of the level irradiance, app.
set -o pipefail
touch layers/atmosphere/shaders/*.slang apps/stw/shaders/*.slang layers/atmosphere/src/*.rs apps/stw/src/*.rs
cargo check --release -p stw-app 2>&1 | grep -E "^(error|warning)|Finished" -A8 || exit 1
cargo test --release -p stw-atmosphere --test hours -- --nocapture || exit 1
cargo test --release -p stw-atmosphere --test irradiance --no-run && tools/gpu-lock --shared cargo test --release -p stw-atmosphere --test irradiance -- --nocapture || exit 1
cargo build --release -p stw-app && echo APP BUILT
