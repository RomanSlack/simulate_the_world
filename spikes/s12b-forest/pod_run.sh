#!/usr/bin/env bash
# S12b stages on the rented L40S pod, one stage per call (each GPU lock hold a few minutes):
#   STW_PUSH_DATA=spikes/s12b-l40s STW_PULL_DATA=spikes/s12b-l40s tools/remote spikes/s12b-forest/pod_run.sh <stage>
# Data dir on the pod: $STW_DATA/spikes/s12b-l40s (kfit, sfit, ftab-v5, ftab-b2, kstand pushed from
# the local s12b dir; the 1.3 GB tree library is regrown on the pod in spikes/s12lib and linked).
# Timings from here are L40S numbers, not reference-machine (RTX 4070 SUPER) numbers.
set -uo pipefail
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
export S12B_DIR=spikes/s12b-l40s S12B_FTAB=${FTAB:-ftab-b3.bin} NOREF=1 S12_BAKE_N=512
D=$STW_DATA/$S12B_DIR
B=$CARGO_TARGET_DIR/release/s12b-forest
B12=$CARGO_TARGET_DIR/release/s12-forest
FIN="--latlas --gsky --gcone"
FINF="$FIN --fstart 500 --fwidth 500"   # stand material F alone from 1 km (b09)
# full clock on the L40S (max 2520 MHz): 90% of max
MAXC=$(nvidia-smi --query-gpu=clocks.max.gr --format=csv,noheader,nounits | head -1)
export STW_CLK_MIN=$((MAXC * 9 / 10))
mkdir -p "$D/img" "$STW_DATA/spikes/s12lib" "$STW_DATA/spikes/s12"
log() { echo "P $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg) clk_min $STW_CLK_MIN"; }
log "stage $1"
case $1 in
setup)
  (cd "$S" && cargo build --release 2>&1 | tail -2)
  (cd "$S/../s12-forest" && cargo build --release 2>&1 | tail -2)
  ln -sf "$STW_DATA/spikes/s12lib/library-v4.bin" "$D/library-v4.bin"
  [ -f "$STW_DATA/spikes/s12lib/library-v4.bin" ] || (cd "$STW_DATA/spikes/s12lib" && S12B_DIR=spikes/s12lib $B lib | tail -3)
  for f in kfit-v3.bin sfit-v3.bin ftab-v5.bin; do cp -f "$D/$f" "$STW_DATA/spikes/s12/$f"; done
  ln -sf "$STW_DATA/spikes/s12lib/library-v4.bin" "$STW_DATA/spikes/s12/library-v4.bin"
  nvidia-smi --query-gpu=name,clocks.max.gr,memory.total --format=csv,noheader
  $L --shared $B eng smoke --dist 200 --frames 1 --res 320x180 $FIN 2>&1 | tail -2
  ;;
bake)
  # eng2 calibration bake b3 (G0 tiles on the S12 path, V tiles on eng2), one view-zenith row per hold
  (cd "$S" && cargo build --release 2>&1 | tail -1)
  cd "$D"
  for r in 0 1 2 3 4 5 6 7; do
    [ -f bake-rows-ftab-b3/row-$r.bin ] || $L --shared bash -c "S12B_FTAB=ftab-b3.bin $B bake --row $r >> bake-b3.log 2>&1"
    log "bake row $r"
  done
  [ -f ftab-b3.bin ] || S12B_FTAB=ftab-b3.bin $B bake --merge >> bake-b3.log 2>&1
  ls -la ftab-b3.bin ;;
ladder-near)
  $L --shared bash -c "BIN=$B $S/ladder.sh g${TP:-8} 64 'side60 low20 hot40' cam '30 3 0.3' -- $FIN" ;;
ladder-far)
  $L --shared bash -c "BIN=$B $S/ladder.sh f${TP:-8} 64 'side60 low20 hot40' cam '16000 4000 1000 200' -- $FIN" ;;
ladder-ff)
  $L --shared bash -c "BIN=$B $S/ladder.sh ff${TP:-8} 64 'side60 low20 hot40' cam '4000 1000' -- $FINF" ;;
ladder-kst)
  # kstand off, side60 far: the stand coverage fit's own effect
  $L --shared bash -c "S12_NOKST=1 BIN=$B $S/ladder.sh k${TP:-8} 64 side60 cam '4000 1000 200' -- $FIN" ;;
pop1)
  R="--range 340 575 --res 960x540"
  $L --shared bash -c "$B pop pa1 $R $FIN; $B pop pf1 $R $FIN --fade 0.5; $B pop pw1 $R $FIN --fade 0.5 --awiden" 2>&1 | grep -E "pop >|panic|rror" ;;
pop8)
  R="--range 340 575 --res 960x540"
  $L --shared bash -c "$B pop pa8 $R $FIN --pspp 8; $B pop pw8 $R $FIN --fade 0.5 --awiden --pspp 8" 2>&1 | grep -E "pop >|panic|rror" ;;
bench-quick)
  # S12 (v7b source, commit a79aa34) and S12b on the same approach in one exclusive hold
  $L bash -c "BIN=$B12 $S/bench.sh s12q quick; BIN=$B $S/bench.sh s12bq quick $FIN; BIN=$B $S/bench.sh s12bqf quick $FINF"
  cp -f "$STW_DATA/spikes/s12/bench-s12q.csv" "$D/" ;;
bench-full)
  $L bash -c "BIN=$B $S/bench.sh s12b-full $FINF" ;;
bench-s12full)
  $L bash -c "BIN=$B12 $S/bench.sh s12full"
  cp -f "$STW_DATA/spikes/s12/bench-s12full.csv" "$D/" ;;
prof)
  export S12_PROF_N=6 S12_PROF_CFG=all
  $L bash -c "$S/clk.sh prof-g7 $B prof g7 $FIN; $S/clk.sh prof-g7f $B prof g7f $FINF; $S/clk.sh prof-g7n $B prof g7n --latlas --gsky; $S/clk.sh prof-g7s $B prof g7s $FIN --skip; $S/clk.sh prof-g7w $B prof g7w $FIN --fade 0.5 --awiden; $S/clk.sh prof-c7 $B prof c7" ;;
prof-split)
  export S12_PROF_N=6 S12_PROF_CFG=all,nocones,novol,nogeom,noctrace
  $L bash -c "$S/clk.sh prof-g7x $B prof g7x $FINF" ;;
*) echo "unknown stage $1"; exit 2 ;;
esac
log "end $1"
