#!/bin/bash
# geology-0008 arms: NAME=FIELD_DIR (under $STW_DATA/derived/geology/rock, or "main") ... ; renders vv009 and vv001 per arm on the pod (tools/remote layers/geology/tools/slab_arms.sh base=main alb16=scratch-...)
set -u
R=$STW_DATA/derived/geology/rock
for arm in "$@"; do
  name=${arm%%=*}; dir=${arm#*=}
  for v in vv009 vv001; do
    if [ "$dir" = main ]; then bench/mountains/render.sh $v out/arms/$name/$v | tail -1
    else STW_GEOLOGY_ROCK=$R/$dir bench/mountains/render.sh $v out/arms/$name/$v | tail -1; fi
  done
done
