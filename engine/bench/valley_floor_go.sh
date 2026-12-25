#!/bin/bash
# Build, then render one pair run: bench/valley_floor_go.sh RUN views...  (on the pod)
set -o pipefail
/root/l2/l2slot env CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(warning|error)|-->|slangc failed|Finished" -A4 | head -60 || exit 1
exec bench/valley_floor_pair.sh "$@"
