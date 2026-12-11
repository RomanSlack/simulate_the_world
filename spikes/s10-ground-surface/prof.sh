#!/usr/bin/env bash
# S10b profiling: per-pass GPU ms at fixed descent distances for each site.
# One exclusive GPU lock per site; all configurations of the call run inside that
# hold (keep the total under about 5 minutes):
#   ./prof.sh "TAG1 --opt 0" "TAG2 --opt 8" ...      (common args via S10_PROF_ARGS)
# Samples GPU power state and clock every 100 ms into out/s10/pstate-prof-<site>-<TAG1>.csv
# and prints the clock range over the hold after the first 4 s.
set -euo pipefail
cd "$(dirname "$0")"
OUT=../../out/s10
LOCK=../../tools/gpu-lock
mkdir -p "$OUT"
BIN=${S10_BIN:-/data/stw/cargo-target/ground2/release/s10-ground-surface}
COMMON=${S10_PROF_ARGS:---w 960 --h 540 --reps 5 --warm 3}
first=${1%% *}
for site in ${S10_SITES:-talus oak fan}; do
  echo "== $site load: $(cut -d' ' -f1-3 /proc/loadavg)"
  $LOCK bash -c '
    log=$1; bin=$2; site=$3; common=$4; shift 4
    nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu,power.draw,clocks_event_reasons.active --format=csv,noheader -lms 100 > "$log" &
    smi=$!
    for cfg in "$@"; do
      tag=${cfg%% *}; rest=${cfg#* }
      [ "$rest" = "$cfg" ] && rest=""
      $bin profile --site "$site" --tag "$tag" $common $rest 2>&1 | grep -E "^profile" || true
    done
    kill $smi' _ "$OUT/pstate-prof-$site-$first.csv" "$BIN" "$site" "$COMMON" "$@"
  awk -F', ' '{n++; c[n]=$3+0; p[n]=$2; r[n]=$7} END {s=41; lo=1e9; hi=0; np0=0; nlow=0; nthr=0; for(i=s;i<=n;i++){if(c[i]<lo)lo=c[i]; if(c[i]>hi)hi=c[i]; if(p[i]=="P0")np0++; if(c[i]<2400)nlow++; if(r[i]!~/^0x0+$/)nthr++} printf "   clocks after first 4 s: %d..%d MHz, P0 %d/%d samples, below 2400 MHz %d, throttle reason set %d\n", lo, hi, np0, n-s+1, nlow, nthr}' "$OUT/pstate-prof-$site-$first.csv"
done
