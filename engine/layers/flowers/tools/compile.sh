#!/bin/bash
# Pod only, inside one build slot: check the crate, build its tests, then the app.
set -euo pipefail
# swapped sources keep their old times: cargo must see them as new
touch layers/flowers/shaders/flowers.slang layers/flowers/src/*.rs layers/flowers/src/mesh/*.rs
cargo check --release -p stw-flowers --tests
cargo test --release -p stw-flowers --no-run
cargo build --release -p stw-app
