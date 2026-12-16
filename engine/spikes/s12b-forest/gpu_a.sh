#!/usr/bin/env bash
# S12b GPU batch A: short shared holds (correctness), then one exclusive timing hold.
#   spikes/s12b-forest/gpu_a.sh   (takes the locks itself)
set -uo pipefail
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
export BIN=/data/stw/spikes/s12b/s12b-e2
cd /data/stw/spikes/s12b
log() { echo "A $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
$L --shared bash -c "$S/ladder.sh e2 64 side60 cam '16000 4000 1000 200' -- --latlas"; log "hold 1: e2 ladder far"
$L --shared bash -c "$S/ladder.sh e2 64 side60 cam '30 3 0.3' -- --latlas"; log "hold 2: e2 ladder near"
[ -f kstand-v1.bin ] || $L --shared bash -c "$BIN kstand > kstand-v1.log 2>&1"; log "hold 3: kstand"
S12_NOKST=1 S12_PROF_N=6 S12_PROF_CFG=all,nocones $L $S/clk.sh prof-c1 $BIN prof c1; log "hold 4a: prof old path"
S12_NOKST=1 S12_PROF_N=6 S12_PROF_CFG=all,noctrace,novol,nogeom $L $S/clk.sh prof-e2 $BIN prof e2 --latlas; log "hold 4b: prof eng2"
log end
