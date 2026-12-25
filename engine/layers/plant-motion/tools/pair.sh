#!/bin/bash
# Clips of the same seconds with and without STW_PLANT_OSC from one binary, measured and laid out
# as strips. On the pod: tools/remote layers/plant-motion/tools/pair.sh OUTDIR "view:wind ..." [seconds]
# Views as in layers/wind/tools/clip.sh (which takes the GPU lock per clip).
set -uo pipefail
D=$1; SETS=$2; S=${3:-4}
mkdir -p "$D"
BIN=$CARGO_TARGET_DIR/release/stw
[ "$BIN" -nt layers/plant-motion/shaders/sway.slang ] || { echo "stw is older than the shaders: build first"; exit 1; }
for set in $SETS; do
  v=${set%%:*}; w=${set#*:}
  for o in 0 1; do
    n="$D/$v-$w-osc$o"
    STW_PLANT_OSC=$o STW_WIND=$w layers/wind/tools/clip.sh "$n.mp4" "$v" "$S" > "$n.txt" 2>&1 || tail -3 "$n.txt"
    # eight frames 0.4 s apart, and one full frame
    ffmpeg -v error -y -i "$n.mp4" -vf "select='not(mod(n,20))',scale=640:-1,tile=4x2" -frames:v 1 -q:v 4 "$n-strip.jpg"
    ffmpeg -v error -y -ss 2 -i "$n.mp4" -frames:v 1 -q:v 3 "$n-still.jpg"
  done
  python3 layers/wind/tools/motion.py "$D/$v-$w-osc0.mp4" "$D/$v-$w-osc1.mp4"
done
