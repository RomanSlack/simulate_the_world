#!/usr/bin/env bash
# S12b GPU batch D: exclusive profile holds of the eng2 options (one change per run).
set -uo pipefail
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
BIN=${BIN:-/data/stw/spikes/s12b/s12b-e5}
cd /data/stw/spikes/s12b
log() { echo "D $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
export S12_NOKST=1 S12_PROF_N=6 S12_PROF_CFG=all,nocones,novol,nogeom
$L bash -c "$S/clk.sh prof-e5 $BIN prof e5 --latlas; $S/clk.sh prof-e5g $BIN prof e5g --latlas --gsky"; log "hold 1: e5, +gsky"
$L bash -c "$S/clk.sh prof-e5gs $BIN prof e5gs --latlas --gsky --skip; $S/clk.sh prof-c5 $BIN prof c5"; log "hold 2: +skip, old path"
log end
