#!/bin/bash
# Far cirrus before and after (Valley View profile): orbit stack plus the ground views, from one base on one pod.
# out/patch/before.slang is the shader without the step. PPMs stay in /root/clouds-orb.
set -uo pipefail
export CARGO_BUILD_JOBS=3
# tools/remote syncs changed sources back: the trap puts the shader and its date back.
mkdir -p out/cab; R=$PWD
F=layers/clouds/shaders/clouds_common.slang O=/root/clouds-orb2 S=layers/clouds/tools/orbit
mkdir -p $O; cp -p $F $O/after.slang; cp out/patch/before.slang $O/
trap "cp -p $O/after.slang $F" EXIT
for tag in before after; do
  cp $O/after.slang $F
  if [ $tag = before ]; then cp $O/before.slang $F; fi
  touch $F layers/clouds/src/*.rs
  cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished" -A6
  cp $CARGO_TARGET_DIR/release/stw /root/stw-clouds-d-$tag
  SKIP_EXTRA=1 bash $S/stack.sh $O $tag --clouds-profile valley-view | tail -3
  STW_DATA=/root/clouds-ref /root/clouds-venv/bin/python $S/score.py $O/$tag wasatch 40.65 -111.80 /root/clouds-ref/refs/clouds/orbit/wasatch_2012-06-25_MODIS_Terra_CorrectedReflectance_TrueColor.png --out $R/out/cab/$tag.json 2>&1 | tail -12
done
cd $R; /root/clouds-venv/bin/python - <<'P'
from PIL import Image
import glob
f=[sorted(glob.glob(f'/root/clouds-orb2/{t}/on/*.ppm')) for t in ('before','after')]
s=Image.new('RGB',(480*len(f[0]),540))
for r,row in enumerate(f):
    for c,p in enumerate(row): s.paste(Image.open(p).convert('RGB').resize((480,270)),(480*c,270*r))
s.save('out/cab/orbit.jpg',quality=90)
P
