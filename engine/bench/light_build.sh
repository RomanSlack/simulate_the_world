#!/bin/bash
# builds stw on the pod; prints errors; exit status is cargo's
cd "$(dirname "$0")/.."
CARGO_BUILD_JOBS=4 cargo build --release -p stw-app > /tmp/light-build.log 2>&1; r=$?
grep -E "^(error|warning)" -A9 /tmp/light-build.log | head -60; tail -2 /tmp/light-build.log; exit $r
