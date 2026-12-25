#!/bin/bash
# Pod only, inside one build slot: the crate's tests first (they fail fast), then the app.
set -euo pipefail
# swapped sources keep their old times: cargo must see them as new
touch layers/flowers/shaders/flowers.slang layers/flowers/src/*.rs layers/flowers/src/mesh/*.rs
cargo test --release -p stw-flowers --no-run
[ "${APP:-1}" = 0 ] || cargo build --release -p stw-app
