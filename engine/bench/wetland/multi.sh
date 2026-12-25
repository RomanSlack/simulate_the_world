#!/bin/bash
# on pod: multi.sh BIN OUT WARM UTC "poses" [flags]   one process, many poses
BIN=$1; O=$2; W=$3; U=$4; P=$5; shift 5; mkdir -p $O; tools/gpu-lock --shared timeout 300 $BIN --headless --no-hud --shots 0 --shots-dir $O --warm $W --utc $U --clouds --trees --grass --shrubs --rock --forest --materials analytic --rivers --stand 40.701214,-111.858794,156,0 --poses "$P" "$@" > $O/log-${U//:/}.txt 2>&1 || tail -5 $O/log-*.txt
python3 - $O <<'X'
import sys,glob,os
from PIL import Image
for f in glob.glob(sys.argv[1]+'/*.ppm'):
    Image.open(f).save(f.replace('-shot-00000','')[:-4]+'.jpg',quality=92)
X
