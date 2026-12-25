#!/bin/bash
# The storm's contract tests on the CPU, with the ignored ones (found bugs, which fail).
# tools/remote layers/weather/tools/hold_storm.sh
set -e
export STW_SKIP_GPU=1 CARGO_BUILD_JOBS=3
slot=/root/l5/l5slot; [ -x $slot ] || slot=env
t=(-p stw-weather -p stw-clouds -p stw-snow-ice --test storm_contract --test front_contract)
$slot cargo test "${t[@]}" --no-run
cargo test "${t[@]}" --no-fail-fast -- --nocapture --include-ignored
