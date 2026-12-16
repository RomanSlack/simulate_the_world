#!/usr/bin/env bash
# S12b GPU batch E (after D): azimuth-binned light atlas (e6) accuracy with the S12 calibration, then
# B (F-only + eng2 bake), then final ladders for 3 suns, then C (pop).
set -uo pipefail
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
export BIN=/data/stw/spikes/s12b/s12b-e6
cd /data/stw/spikes/s12b
log() { echo "E $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
$L --shared bash -c "S12_NOKST=1 $S/ladder.sh e6 64 side60 cam '16000 4000 1000 200 3 0.3' -- --latlas --gsky --skip"; log "hold 1: e6 ladder"
$S/gpu_b.sh; log "batch B done"
export S12B_FTAB=ftab-b2.bin
$L --shared bash -c "$S/ladder.sh f6 64 side60 cam '16000 4000 1000 200 3 0.3' -- --latlas --gsky --skip"; log "hold 2: f6 side60"
$L --shared bash -c "$S/ladder.sh f6 64 'low20 hot40' cam '16000 4000 1000 200' -- --latlas --gsky --skip"; log "hold 3: f6 low20 hot40 far"
$L --shared bash -c "$S/ladder.sh f6 64 'low20 hot40' cam '3 0.3' -- --latlas --gsky --skip"; log "hold 4: f6 low20 hot40 near"
$L --shared bash -c "$S/ladder.sh f6 64 'side60 low20 hot40' cam '30' -- --latlas --gsky --skip"; log "hold 5: f6 30 m"
$S/gpu_c.sh; log "batch C done"
log end
