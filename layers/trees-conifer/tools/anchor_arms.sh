#!/bin/bash
# trees-conifer-0032 arms: base (anchor off), anchor, anchor + median end members; class masks once per view
set -u
SCR=$STW_DATA/derived/geology/rock/scratch-forest1-v21q-armed
for v in "$@"; do
  X=""; [ $v = vv014 ] && X="--lens-vignetting -0.8226,0.6387,-0.2484"
  O=out/anchor/$v
  STW_ROCK1_ANCHOR=0 bench/mountains/render.sh $v $O/base $X | tail -1
  bench/mountains/render.sh $v $O/anchor $X | tail -1
  STW_GEOLOGY_ROCK=$SCR bench/mountains/render.sh $v $O/median $X | tail -1
  bench/mountains/render.sh $v $O/rockcov $X --rock-coverage | tail -1
  STW_STAND_DEBUG=11 bench/mountains/render.sh $v $O/d11 $X | tail -1
done
python3 -c "
import glob
from PIL import Image
for p in glob.glob('out/anchor/*/*/shot-00000.ppm'): Image.open(p).save(p[:-4] + '.png')"
find out/anchor -name "*.ppm" -delete
