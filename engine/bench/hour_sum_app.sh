#!/bin/bash
# lane hour-sum, on the pod: check the app, then build it.
set -o pipefail
touch layers/atmosphere/shaders/*.slang apps/stw/shaders/*.slang layers/atmosphere/src/*.rs apps/stw/src/*.rs
cargo check --release -p stw-app && echo CHECK PASSED && cargo build --release -p stw-app && echo APP BUILT
