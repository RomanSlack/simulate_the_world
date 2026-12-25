#!/bin/bash
# Frame-graph A/B on one binary (fast-graph lane): per-pass timing of the default build against its
# switches off, one pose after the other, plus the compiled frame plan. Shared lock: indicative
# numbers. Runs on the pod: tools/remote bench/fast_graph.sh OUT_DIR
set -uo pipefail
OUT=$1; mkdir -p "$OUT"
B=$CARGO_TARGET_DIR/release/stw
OFF="WGPU_VALIDATION_INDIRECT_CALL=1;STW_BRIDGE_ALIAS=0;STW_LIGHT_STUBS=1;STW_SKIP_IDLE=0"
for p in ${POSES:-owner olympus-air}; do # four runs at once at most: each holds about 3 GB
  RUNS="new|$p|STW_GRAPH_DUMP=/tmp/fg-$p.txt|$B old|$p|$OFF|$B ind|$p|WGPU_VALIDATION_INDIRECT_CALL=1|$B new2|$p||$B" \
    bench/swarm_perf.sh "$OUT/$p"
  cp "/tmp/fg-$p.txt" "$OUT/"
done
