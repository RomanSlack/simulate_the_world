#!/bin/bash
# The crate's CPU tests with the noise (0) and with the shared thicket field (1), numbers shown.
#   tools/remote layers/shrubs/tools/field_test.sh ["0 1"]
set -uo pipefail
slot=/root/l2/l2slot; [ -x $slot ] || slot=env
$slot env CARGO_BUILD_JOBS=2 cargo test -p stw-shrubs --lib --no-run || exit 1
for m in ${1:-0 1}; do
  echo "=== STW_SHRUBS_FIELD=$m"
  STW_SKIP_GPU=1 STW_SHRUBS_FIELD=$m cargo test -p stw-shrubs --lib -- --nocapture --test-threads 2 2>&1 | grep -v "^warning\|Compiling\|Finished\|^$"
done
