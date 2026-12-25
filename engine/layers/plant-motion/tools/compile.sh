#!/bin/bash
# Compile every shader that includes sway.slang or wind.slang, on the pod, without cargo.
S=$(ls -d "${STW_DATA:-/data/stw}"/tools/slang/*/bin/slangc | head -1)
I=$(for d in layers/*/shaders layers/trees-conifer/stand/shaders; do echo -I "$d"; done)
for f in $(grep -lE '#include ".*(sway|wind).slang"' layers/*/shaders/*.slang layers/trees-conifer/stand/shaders/*.slang | grep -v plant-motion); do
  nice "$S" "$f" -target spirv -O1 -matrix-layout-column-major -fvk-use-entrypoint-name $I -o /dev/shm/wb2.spv > /dev/shm/wb2.txt 2>&1 && echo "ok $f" || { echo "FAILED $f"; grep -A4 error /dev/shm/wb2.txt | head -20; }
done
