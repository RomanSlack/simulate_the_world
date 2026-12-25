#!/bin/bash
# Frame-graph A/B on one binary (fast-graph lane): per-pass timing of the default build against each
# switch off, at the owner and olympus-air poses, plus the compiled frame plan. Shared lock:
# indicative numbers. Runs on the pod: tools/remote bench/fast_graph.sh OUT_DIR
set -uo pipefail
OUT=$1; mkdir -p "$OUT"
B=$CARGO_TARGET_DIR/release/stw
R=""
for p in ${POSES:-owner olympus-air}; do
  R+=" $p-new|$p|STW_GRAPH_DUMP=/tmp/fg-$p.txt|$B $p-old|$p|WGPU_VALIDATION_INDIRECT_CALL=1;STW_BRIDGE_ALIAS=0;STW_LIGHT_STUBS=1;STW_SKIP_IDLE=0|$B"
  R+=" $p-ind|$p|WGPU_VALIDATION_INDIRECT_CALL=1|$B $p-new2|$p||$B"
done
RUNS="$R" WARM=${WARM:-700} bench/swarm_perf.sh "$OUT/perf"
cp /tmp/fg-*.txt "$OUT/"
