#!/bin/bash
# On the pod, from engine/: grass.slang alone into a copy of a built stw, then render. No cargo.
# try_shader.sh STW OLD_SPV OUT "views" "variants"
set -uo pipefail
S=$(ls /workspace/stw/tools/slang/*/bin/slangc | head -1); mkdir -p "$3"
nice "$S" layers/grass/shaders/grass.slang -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name \
  -I layers/grass/shaders -I layers/planet-shape/shaders -I layers/procgen-core/shaders -o /root/gb3-new.spv 2>&1 | grep -A6 "error" && exit 1
python3 layers/grass/tools/swap_spv.py "$1" "$2" /root/gb3-new.spv /root/gb3-stw-try && chmod +x /root/gb3-stw-try || exit 1
STW_BIN=/root/gb3-stw-try layers/grass/tools/sward_shots.sh "$3" "$4" "$5"
