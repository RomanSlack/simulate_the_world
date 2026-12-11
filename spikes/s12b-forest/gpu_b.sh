#!/usr/bin/env bash
# S12b GPU batch B: F-only renders at 1 and 4 km, then the eng2 bake (F table + V calibration
# rendered with the light atlas), one view-zenith row per short shared hold.
set -uo pipefail
export RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4 CARGO_BUILD_JOBS=4
renice -n 19 -p $$ > /dev/null
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
export BIN=${BIN:-/data/stw/spikes/s12b/s12b-e6}
cd /data/stw/spikes/s12b
log() { echo "B $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
$L --shared bash -c "$S/ladder.sh fo 16 'side60 low20 hot40' cam '4000 1000' -- --fstart 0 --fwidth 1"; log "hold 1: F-only 1 and 4 km"
export S12B_FTAB=ftab-b2.bin S12_BAKE_N=512
for r in 0 1 2 3 4 5 6 7; do
  [ -f bake-rows-ftab-b2/row-$r.bin ] || $L --shared bash -c "$BIN bake --row $r >> bake-b2.log 2>&1"
  log "bake row $r"
done
[ -f ftab-b2.bin ] || $BIN bake --merge >> bake-b2.log 2>&1
log "merged $(ls ftab-b2.bin 2>/dev/null)"
log end
