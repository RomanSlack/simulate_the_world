#!/bin/bash
# On the pod: compile the shader versions that cost_ab.sh and cost_lighting.sh compare, into out/spv.
# First, in the worktree on the desktop (the pod has no git), the shaders before this lane:
#   mkdir -p out/src; for n in sun_vis local_light; do git show ac75291ba:engine/layers/lighting-gi/shaders/$n.slang > out/src/base_$n.slang; done
# `new` carries the base's sky_vis.y (the swarm branch changed that line in between), so only this lane's changes differ.
L=layers; S=$L/lighting-gi/shaders; O=out/spv; SL=$(ls -t /workspace/stw/tools/slang/*/bin/slangc | head -1)
one() { nice $SL "$1" -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name -I $S -I $L/procgen-core/shaders -I $L/planet-shape/shaders -I $L/render-core/shaders -o "$2" || echo "FAILED $1"; }
mkdir -p $O/{base,new,cntbase,cntnew}
sed 's/o.sky_vis.y = vcloud \* vh;/o.sky_vis.y = vcloud;/' $S/sun_vis.slang > out/src/new_sun_vis.slang
for v in base new; do
  python3 bench/cost_count.py out/src/${v}_sun_vis.slang out/src/cnt_$v.slang
  one out/src/${v}_sun_vis.slang $O/$v/sun_vis.spv; one out/src/cnt_$v.slang $O/cnt$v/sun_vis.spv
done
one out/src/base_local_light.slang $O/base/local_light.spv; one $S/local_light.slang $O/new/local_light.spv
for v in base new; do cp $O/$v/local_light.spv $O/cnt$v/; done
