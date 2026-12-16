#!/usr/bin/env bash
# S12b GPU batch C: S7 pop metric over the 3 to 100 m part of the approach (frames 340 to 575 of
# 730), 960x540, abrupt vs fades vs alpha widening, single sample and 8 jittered samples per image.
set -uo pipefail
export RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4 CARGO_BUILD_JOBS=4
renice -n 19 -p $$ > /dev/null
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
BIN=${BIN:-/data/stw/spikes/s12b/s12b-e6}
cd /data/stw/spikes/s12b
log() { echo "C $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
R="--range 340 575 --res 960x540"
$L --shared bash -c "S12_NOKST=1 $BIN pop pa1 $R --latlas; S12_NOKST=1 $BIN pop pf1 $R --latlas --fade 0.5; S12_NOKST=1 $BIN pop pw1 $R --latlas --fade 0.5 --awiden" 2>&1 | grep -E "pop >|panic|rror"; log "hold 1: pop 1 spp"
$L --shared bash -c "S12_NOKST=1 $BIN pop pa8 $R --latlas --pspp 8" 2>&1 | grep -E "pop >|panic|rror"; log "hold 2: pop abrupt 8 spp"
$L --shared bash -c "S12_NOKST=1 $BIN pop pw8 $R --latlas --fade 0.5 --awiden --pspp 8" 2>&1 | grep -E "pop >|panic|rror"; log "hold 3: pop fades 8 spp"
log end
