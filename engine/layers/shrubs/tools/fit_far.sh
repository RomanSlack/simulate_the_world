#!/bin/bash
# On the pod: drawn crowns against the far statistics (tests/cpu, ADR 0185). Usage: fit_far.sh NEW_DIR
set -euo pipefail
D=$1; mkdir -p "$D"
"$STW_DATA/tools/slang/2026.23.1/bin/slangc" layers/shrubs/tests/cpu/crown_walk.slang -target cpp -I layers/procgen-core/shaders -o "$D/gen.cpp"
cat "$D/gen.cpp" layers/shrubs/tests/cpu/crown_walk.cpp > "$D/all.cpp"
c++ -O3 -w "$D/all.cpp" -o "$D/run"
"$D/run" > "$D/out.txt"
python3 layers/shrubs/tools/fit_far.py "$D/out.txt"
