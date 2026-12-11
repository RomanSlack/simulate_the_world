#!/usr/bin/env bash
# S12 GPU work as a few short holds of the GPU lock (each about 4 to 5 minutes; the shared queue
# was 40 minutes per acquisition on 2026-12-11, so holds are packed rather than split finer).
# Frozen binary. Re-runnable: every step skips what already exists.
L=/home/roman/simulate_the_world/tools/gpu-lock
S=/home/roman/simulate_the_world/.claude/worktrees/agent-a936e040eea526ce4/spikes/s12-forest
export BIN=/data/stw/spikes/s12/bin/s12-v7b
export S12_BAKE_N=512          # bake tiles 25.6 m at 5 cm (row 0 was baked at 768)
cd /data/stw/spikes/s12
log() { echo "v7 $* $(date -Is)"; }
log start
missing() { local m=""; for r in "$@"; do [ -f bake-rows-v5/row-$r.bin ] || m="$m,$r"; done; echo "${m#,}"; }
[ "$(ls img/ref-cam-side60-*.f32 2>/dev/null | wc -l)" -ge 7 ] || $L --shared $S/refs.sh 32 side60 cam; log "refs side60 cam"
r=$(missing 0 1 2 3); [ -n "$r" ] && $L --shared $BIN bake --row "$r" >> bake6.log 2>&1; log "bake rows 0-3"
r=$(missing 4 5 6 7); [ -n "$r" ] && $L --shared $BIN bake --row "$r" >> bake6.log 2>&1; log "bake rows 4-7"
[ -f ftab-v5.bin ] || $BIN bake --merge >> bake6.log 2>&1
log "bake merged $(ls ftab-v5.bin 2>/dev/null)"
$L --shared bash -c "$S/ladder.sh e4 64 side60 cam; $S/refs.sh 32 side60 eye '16000 4000 1000 200'; $S/ladder.sh e4 64 side60 eye; $S/refs.sh 32 low20 cam"
log "hold: ladder side60 cam+eye, refs low20"
$L --shared bash -c "$S/ladder.sh e4 64 low20 cam; $S/refs.sh 32 hot40 cam; $S/ladder.sh e4 64 hot40 cam; for d in 1000 30; do [ -f img/ref2-cam-side60-\$d.f32 ] || $BIN ref ref2-cam-side60-\$d --dist \$d --sun side60 --obs cam --spp 32 --res 960x540 --seed 7 | tail -1; done"
log "hold: low20 + hot40 ladders, ref2"
# pop at 960x540 (a quarter of 1080p pixels) in two halves of the 730-frame approach
for rg in "0 365" "365 730"; do
  set -- $rg
  [ -f pop-pop4-$1-$2.csv ] || $L --shared $BIN pop pop4 --range $1 $2 --res 960x540 >> pop4.log 2>&1
  log "pop $1-$2"
done
$L $S/bench.sh v7 > bench-v7.log 2>&1
log "bench (exclusive) done"
log end
