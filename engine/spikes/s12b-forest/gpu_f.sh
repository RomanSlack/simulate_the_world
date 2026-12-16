#!/usr/bin/env bash
# S12b GPU batch F: near ladders with --gcone (shared), then timing (exclusive holds, clocks logged):
# S12 v7b and S12b final on the same approach in one hold (quick, like for like), the S12b full
# bench, then one-change A/B profiles.
set -uo pipefail
export RAYON_NUM_THREADS=4 OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4 CARGO_BUILD_JOBS=4
renice -n 19 -p $$ > /dev/null
S=$(cd "$(dirname "$0")" && pwd)
L=$S/../../tools/gpu-lock
B7=/data/stw/spikes/s12b/s12b-e7
FIN="--latlas --gsky --gcone"
FINF="$FIN --fstart 500 --fwidth 500"   # stand material F alone from 1 km (b09)
cd /data/stw/spikes/s12b
log() { echo "F $* $(date -Is) load $(cut -d' ' -f1-3 /proc/loadavg)"; }
log start
export S12B_FTAB=ftab-b2.bin
$L --shared bash -c "BIN=$B7 $S/ladder.sh g7 64 'side60 low20 hot40' cam '30 3 0.3' -- $FIN"; log "hold 0: g7 near ladders"
# S12 v7b reads its own data dir, S12b the s12b dir with the eng2 bake
$L bash -c "BIN=/data/stw/spikes/s12/bin/s12-v7b $S/bench.sh s12q quick; BIN=$B7 $S/bench.sh s12bq quick $FIN; BIN=$B7 $S/bench.sh s12bqf quick $FINF"; log "hold 1: quick S12 vs S12b"
$L bash -c "BIN=$B7 $S/bench.sh s12b-full $FINF"; log "hold 2: S12b full bench"
export S12_PROF_N=6 S12_PROF_CFG=all
$L bash -c "$S/clk.sh prof-g7 $B7 prof g7 $FIN; $S/clk.sh prof-g7f $B7 prof g7f $FINF; $S/clk.sh prof-g7n $B7 prof g7n --latlas --gsky; $S/clk.sh prof-g7s $B7 prof g7s $FIN --skip; $S/clk.sh prof-g7m $B7 prof g7m $FIN --mipbias 1; $S/clk.sh prof-g7b $B7 prof g7b $FIN"; log "hold 3: A/B profiles"
S12_PROF_CFG=all,nocones,novol,nogeom,noctrace $L bash -c "$S/clk.sh prof-g7x $B7 prof g7x $FIN; $S/clk.sh prof-g7w $B7 prof g7w $FIN --fade 0.5 --awiden"; log "hold 4: pass split + fades cost"
log end
