#!/bin/bash
# On the pod, from engine/: compile grass.slang alone and render with it (STW_GRASS_SPV), no cargo.
# try_shader.sh OUT "views" "variants"
set -uo pipefail
S=$(ls -d /workspace/stw/tools/slang/*/bin/slangc "${STW_DATA:-/data/stw}"/tools/slang/*/bin/slangc 2>/dev/null | head -1)
mkdir -p "$1"; spv=$(realpath "$1")/grass.spv
"$S" layers/grass/shaders/grass.slang -target spirv -O2 -matrix-layout-column-major -fvk-use-entrypoint-name \
  -I layers/grass/shaders -I layers/planet-shape/shaders -I layers/procgen-core/shaders -o "$spv" 2>&1 | grep -A6 "error" && exit 1
export STW_GRASS_SPV=$spv
layers/grass/tools/sward_shots.sh "$1" "$2" "$3"
