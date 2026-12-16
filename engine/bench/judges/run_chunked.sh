#!/usr/bin/env bash
# Run a GPU stage of calibrate.py in chunks of at most about 4 minutes of work, each chunk under its
# own `tools/gpu-lock --shared`, so exclusive timing runs and other agents get the GPU in between.
# Usage: bench/judges/run_chunked.sh features|game-make|game [ROOT]
set -u
here=$(cd "$(dirname "$0")" && pwd)
root=${2:-/data/stw/bench/judges/calib}
while true; do
  "$here/../../tools/gpu-lock" --shared /data/stw/.venv/bin/python -I "$here/calibrate.py" "$1" \
    --root "$root" --max-seconds 240
  rc=$?
  [ "$rc" -eq 3 ] || exit "$rc"
  sleep 3  # release long enough for a waiting exclusive (timing) run to take the lock
done
