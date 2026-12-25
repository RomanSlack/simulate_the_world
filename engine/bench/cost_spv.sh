#!/bin/bash
# On the pod: compile the shader versions bench/cost_lighting.sh compares (sources in out/src, results in out/spv).
# `new` and `cntnew` carry the base's sky_vis.y, so that only this lane's changes differ.
L=layers; S=$L/lighting-gi/shaders; O=out/spv; SL=$(ls -t /workspace/stw/tools/slang/*/bin/slangc | head -1)
one() { nice $SL "$1" -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name -I $S -I $L/procgen-core/shaders -I $L/planet-shape/shaders -I $L/render-core/shaders -o "$2" || echo "FAILED $1"; }
sed 's/o.sky_vis.y = vcloud \* vh;/o.sky_vis.y = vcloud;/' $S/sun_vis.slang > out/src/new_sun_vis.slang
python3 out/src/mkcnt.py out/src/new_sun_vis.slang out/src/cnt_new.slang
mkdir -p $O/{base,new,cntbase,cntnew,half}
one out/src/new_sun_vis.slang $O/new/sun_vis.spv; one $S/local_light.slang $O/new/local_light.spv
one out/src/cnt_new.slang $O/cntnew/sun_vis.spv; cp $O/new/local_light.spv $O/cntnew/
ls -l --time-style=full-iso $O/{new,cntnew,base,cntbase} | awk '{print $5,$7,$9}'
