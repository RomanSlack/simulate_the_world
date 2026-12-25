#!/bin/bash
# Indicative cost A/B under a shared GPU: alternate two stw binaries at the same pose and print
# clouds p50. layers/clouds/tools/photo/ab_cost.sh BIN_A BIN_B [rounds]   (on the pod)
P=40.701214,-111.858794
for pose in "--stand $P,156,2 --utc 2012-06-25T21:00" "--stand $P,96,30 --utc 2012-06-25T21:00" "--stand $P,120,4 --utc 2012-06-26T01:45"; do
  for r in $(seq "${3:-3}"); do for b in "$1" "$2"; do
    d=$(mktemp -d); tools/gpu-lock --shared timeout 100 "$b" --headless --no-hud --shots 0 --shots-dir "$d" --warm 200 $pose --clouds --materials analytic > "$d/log" 2>&1
    echo "$(basename "$(dirname "$(dirname "$b")")") $(grep -A3 '"clouds": {' "$d/log" | grep p50) ${pose:36:8}"; rm -rf "$d"
  done; done
done
