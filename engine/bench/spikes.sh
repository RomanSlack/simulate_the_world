#!/bin/bash
# Long pieces of main-thread work in one live flight, ranked. Run on a pod:
#   tools/remote bench/spikes.sh OUT_DIR [extra stw flags...]
# Prints per section: times over the limit after the first 60 frames, worst and total wall ms, and the
# worst's cpu ms (much less than wall = it waited). STW_SPIKES=MS sets the limit (default 1).
set -uo pipefail
OUT=$1; shift; mkdir -p "$OUT"
export STW_SPIKES=${STW_SPIKES:-1} STW_WARM_START=1
tools/gpu-lock --shared timeout 180 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --size 1920x1080 --pace 60 \
  --stand 40.7200,-111.8750,150,-20 --eye 1600 --fov 50 --utc 2012-06-25T21:00 --input-script apps/stw/scripts/spikes.txt \
  --clouds --trees --grass --shrubs --rock --forest --rivers --materials analytic --stats "$OUT/stats.jsonl" "$@" > "$OUT/log.txt" 2>&1
echo "exit $?"
awk '/^spike: frame/ && $3 >= 60 { w=$6; c=$8; n[$4]++; t[$4]+=w; if (w>m[$4]) { m[$4]=w; mc[$4]=c; f[$4]=$3 } }
  END { for (k in n) printf "%-28s n %5d  worst %8.2f ms (cpu %8.2f, frame %5d)  total %9.1f ms\n", k, n[k], m[k], mc[k], f[k], t[k] }' "$OUT/log.txt" | sort -t'n' -k1,1 | sort -k5,5nr
