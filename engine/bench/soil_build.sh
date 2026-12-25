#!/bin/bash
# Run inside a build slot on the pod: geology's tests compiled, then the app.
cargo test --release --no-run -p stw-geology 2>&1 | grep -E "^(error|warning: unused)|Executable" -A8
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)|Finished" -A8
