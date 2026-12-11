#!/usr/bin/env bash
# S12 v6 GPU work as short chunks, each its own tools/gpu-lock call (about 1 to 4 min per hold):
# references at 30 m and beyond, bake (one mu_v row per hold), engine ladder, pop, then the
# exclusive timing run. Frozen binary. Re-runnable: every step skips what exists.
L=/home/roman/simulate_the_world/tools/gpu-lock
S=/home/roman/simulate_the_world/.claude/worktrees/agent-a936e040eea526ce4/spikes/s12-forest
export BIN=/data/stw/spikes/s12/bin/s12-v6
cd /data/stw/spikes/s12
log() { echo "v6 $* $(date -Is)"; }
log start
$L --shared $S/refs.sh 32 side60 cam; log "refs side60 cam"
for r in 0 1 2 3 4 5 6 7; do
  [ -f bake-rows-v4/row-$r.bin ] || $L --shared $BIN bake --row $r >> bake5.log 2>&1
  log "bake row $r"
done
[ -f ftab-v4.bin ] || $BIN bake --merge >> bake5.log 2>&1
log "bake merged $(ls ftab-v4.bin 2>/dev/null)"
$L --shared $S/ladder.sh e3 64 side60 cam; log "ladder side60 cam"
$L --shared $S/refs.sh 32 side60 eye "16000 4000 1000 200"; log "refs side60 eye"
$L --shared $S/ladder.sh e3 64 side60 eye; log "ladder side60 eye"
for sun in low20 hot40; do
  $L --shared $S/refs.sh 32 $sun cam; log "refs $sun cam"
  $L --shared $S/ladder.sh e3 64 $sun cam; log "ladder $sun cam"
done
for d in 1000 30; do
  [ -f img/ref2-cam-side60-$d.f32 ] || $L --shared $BIN ref ref2-cam-side60-$d --dist $d --sun side60 --obs cam --spp 32 --res 960x540 --seed 7 | tail -1
done
log "ref2"
for a in 0 120 240 360 480 600; do
  b=$((a + 120)); [ $b -gt 730 ] && b=730
  [ -f pop-pop3-$a-$b.csv ] || $L --shared $BIN pop pop3 --range $a $b >> pop3.log 2>&1
  [ $b -eq 720 ] && { [ -f pop-pop3-720-730.csv ] || $L --shared $BIN pop pop3 --range 720 730 >> pop3.log 2>&1; }
  log "pop $a"
done
$L $S/bench.sh v6 > bench-v6.log 2>&1
log "bench (exclusive) done"
log end
