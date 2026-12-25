#!/bin/bash
# The storm's contract tests: compile in a build slot, run outside it.
set -e
export STW_SKIP_GPU=1 CARGO_BUILD_JOBS=3
t=(-p stw-weather -p stw-clouds -p stw-snow-ice --test storm_contract --test front_contract)
/root/l5/l5slot cargo test "${t[@]}" --no-run
cargo test "${t[@]}" --no-fail-fast -- --nocapture --include-ignored
