#!/bin/bash
# lane hour-sum, on the pod: everything the hand-over needs. First call compiles (inside a
# build slot), with "run" it runs the tests (outside it); views: hour_sum_views.sh.
export PATH=/root/l5/bin:$PATH # repeats a crashed linker
if [ "$1" = run ]; then
  STW_SKIP_GPU=1 cargo test --release -p stw-atmosphere --test hours -- --nocapture; echo "HOURS exit $?"
  tools/gpu-lock --shared cargo test --release -p stw-atmosphere --test irradiance -- --nocapture; echo "IRRADIANCE exit $?"
  exit
fi
touch layers/atmosphere/shaders/*.slang apps/stw/shaders/*.slang layers/atmosphere/src/*.rs apps/stw/src/*.rs
cargo test --release --no-run -p stw-atmosphere --test hours --test irradiance; echo "TESTS COMPILED exit $?"
cargo build --release -p stw-app; echo "APP BUILD exit $?"
cargo clippy --release -p stw-atmosphere -p stw-app --all-targets -- -D warnings; echo "CLIPPY exit $?"
