#!/usr/bin/env bash
# S12c stages on the rented L40S pod, one stage per call (each GPU lock hold a few minutes):
#   STW_PULL_DATA=spikes/s12c-l40s tools/remote spikes/s12c-forest-raster/pod_run.sh <stage> [args]
# Data dir on the pod: $STW_DATA/spikes/s12c-l40s, seeded from S12b's pod dir (kfit, sfit, ftab-b3,
# kstand; library-v4.bin linked to the shared cached library, sha256 62b4a6b9...).
# Timings from here are L40S numbers, not reference-machine (RTX 4070 SUPER) numbers.
set -uo pipefail
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
export S12B_DIR=spikes/s12c-l40s S12B_FTAB=${FTAB:-ftab-b3.bin} NOREF=1
D=$STW_DATA/$S12B_DIR
B=$CARGO_TARGET_DIR/release/s12c-forest
FIN="--latlas --gsky --gcone --fstart 500 --fwidth 500"   # S12b final config (F from 1 km)
MAXC=$(nvidia-smi --query-gpu=clocks.max.gr --format=csv,noheader,nounits | head -1)
export STW_CLK_MIN=$((MAXC * 9 / 10))
mkdir -p "$D/img"
log() { echo "P $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg) clk_min $STW_CLK_MIN"; }
build() { (cd "$S" && cargo build --release 2>&1 | grep -E "^(warning: unused|error)|error\[|-->|Finished" | head -40); }
st=$1; shift
log "stage $st $*"
case $st in
setup)
  for f in kfit-v3.bin sfit-v3.bin ftab-b3.bin kstand-v1.bin; do [ -f "$D/$f" ] || cp "$STW_DATA/spikes/s12b-l40s/$f" "$D/"; done
  ln -sf "$STW_DATA/spikes/s12lib/library-v4.bin" "$D/library-v4.bin"
  (cd "$D" && sha256sum kfit-v3.bin sfit-v3.bin ftab-b3.bin kstand-v1.bin && echo "62b4a6b95fa78463203959a8f9bae3ecad454953eb75ad6eb924510598b5e129  library-v4.bin" | sha256sum -c)
  build
  nvidia-smi --query-gpu=name,clocks.max.gr,memory.total --format=csv,noheader
  $L --shared $B eng smoke --dist 200 --frames 1 --res 320x180 $FIN 2>&1 | tail -3
  ;;
build) build ;;
eng)    # eng <tag> [opts]: one render, shared lock
  build; $L --shared $B eng "$@" 2>&1 | tail -4 ;;
ladder) # ladder <prefix> [--suns a,b] [--dists x,y] [opts]: renders, shared lock
  build; $L --shared $B ladder "$@" 2>&1 | grep -vE "^(phase|gpu:|kstand|adapter)" | tail -40 ;;
prof)   # prof <tag> [opts]: per-distance median ms, exclusive lock, clock log
  build; $L bash -c "$S/clk.sh prof-$1 $B prof $*" ;;
bench)  # bench <tag> [quick] [opts]: approach timing, exclusive lock
  build; $L bash -c "BIN=$B $S/bench.sh $*" ;;
pop)    # pop <tag> [opts]: S7 pop metric, shared lock
  build; $L --shared $B pop "$@" 2>&1 | grep -E "pop >|panic|rror" ;;
*) echo "unknown stage $st"; exit 2 ;;
esac
log "end $st"
