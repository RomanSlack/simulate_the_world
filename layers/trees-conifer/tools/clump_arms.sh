#!/bin/bash
# trees-conifer-0033 arms: class-1 clumps off (STW_ROCK1_CLUMPS=0) vs on; vv014 also its class masks
set -u
cargo test -q -p stw-trees-conifer-stand --test model 2>&1 | grep -E "test result|panicked|FAILED" | head -5
for v in "$@"; do
  X=""; [ $v = vv014 ] && X="--lens-vignetting -0.8226,0.6387,-0.2484"
  O=out/clump/$v
  [ "${ONLY_CLUMP:-0}" = 1 ] || STW_ROCK1_CLUMPS=0 bench/mountains/render.sh $v $O/base $X | tail -1
  bench/mountains/render.sh $v $O/clump $X | tail -1
  if [ $v = vv014 ]; then
    [ "${ONLY_CLUMP:-0}" = 1 ] || bench/mountains/render.sh $v $O/rockcov $X --rock-coverage | tail -1
    STW_STAND_DEBUG=11 bench/mountains/render.sh $v $O/d11 $X | tail -1
  fi
done
python3 -c "
import glob
from PIL import Image
for p in glob.glob('out/clump/*/*/shot-00000.ppm'): Image.open(p).save(p[:-4] + '.png')"
find out/clump -name "*.ppm" -delete
