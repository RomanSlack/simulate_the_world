#!/bin/bash
# lane hour-sum, on the pod: CPU table, GPU test of the level irradiance, app build.
set -o pipefail
touch layers/atmosphere/shaders/*.slang apps/stw/shaders/*.slang layers/atmosphere/src/*.rs apps/stw/src/*.rs
cargo test --release -p stw-atmosphere --test hours -- --nocapture || exit 1
cargo test --release -p stw-atmosphere --test irradiance --no-run || exit 1
cargo build --release -p stw-app
