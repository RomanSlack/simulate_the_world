#!/bin/bash
# Clips of the same seconds with and without STW_PLANT_OSC from one binary, measured and laid out
# as strips. On the pod: tools/remote layers/plant-motion/tools/pair.sh OUTDIR "view:wind ..." [seconds]
# Views: grove, shore, oak, or one of layers/wind/tools/clip.sh (which takes the GPU lock per clip).
set -uo pipefail
D=$1; SETS=$2; S=${3:-2}
mkdir -p "$D"
BIN=$CARGO_TARGET_DIR/release/stw
[ "$BIN" -nt layers/plant-motion/shaders/sway.slang ] || { echo "stw is older than the shaders: build first"; exit 1; }
for set in $SETS; do
  v=${set%%:*}; w=${set#*:}
  # closer poses than clip.sh's defaults: one grove, a conifer shore, inside an oak
  case $v in
    grove) c=cottonwood; export TREE=40.69656,-111.86103,193.3,3 FOV=8;;
    shore) c=conifer; export CONIFER=40.60617,-111.69317,145,5 FOV=40;;
    oak) c=conifer; export CONIFER=40.6405,-111.7185,186,6 FOV=22;;
    *) c=$v; unset TREE CONIFER FOV;;
  esac
  for o in 0 1; do
    n="$D/$v-$w-osc$o"
    STW_PLANT_OSC=$o STW_WIND=$w layers/wind/tools/clip.sh "$n.mp4" "$c" "$S" > "$n.txt" 2>&1 || tail -3 "$n.txt"
    # eight frames 0.24 s apart, and one full frame
    ffmpeg -v error -y -i "$n.mp4" -vf "select='not(mod(n,12))',scale=640:-1,tile=4x2" -frames:v 1 -q:v 4 "$n-strip.jpg"
    ffmpeg -v error -y -ss 1 -i "$n.mp4" -frames:v 1 -q:v 3 "$n-still.jpg"
  done
  python3 layers/wind/tools/motion.py "$D/$v-$w-osc0.mp4" "$D/$v-$w-osc1.mp4"
done
