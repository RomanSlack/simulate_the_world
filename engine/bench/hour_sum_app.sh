#!/bin/bash
# lane hour-sum, on the pod: build the app (all shaders fresh).
set -o pipefail
touch layers/atmosphere/shaders/*.slang apps/stw/shaders/*.slang layers/atmosphere/src/*.rs apps/stw/src/*.rs
cargo build --release -p stw-app && echo APP BUILT
