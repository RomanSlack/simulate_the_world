#!/usr/bin/env bash
# Compile the core-coords Slang shaders to SPIR-V (ADR 0001: Slang -> SPIR-V -> naga).
# Outputs in shaders/gen/ are small and committed so the crate builds without Slang.
# Rerun after editing any .slang file here.
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p gen
"$SLANGC" -v
"$SLANGC" precision_probe.slang -I . -target spirv -O2 -fvk-use-entrypoint-name \
  -entry vs_main -stage vertex -entry fs_main -stage fragment \
  -o gen/precision_probe.spv
"$SLANGC" depth_pairs.slang -I . -target spirv -O2 -fvk-use-entrypoint-name \
  -entry vs_main -stage vertex -entry fs_main -stage fragment \
  -o gen/depth_pairs.spv
"$SLANGC" time_determinism.slang -I . -target spirv -O2 -fvk-use-entrypoint-name \
  -entry cs_main -stage compute -o gen/time_determinism.spv
# GPU-driven camera-cell probe (core-coords-0004) imports planet-shape's module.
"$SLANGC" cell_path_probe.slang -I . -I ../../planet-shape/shaders -target spirv -O2 \
  -fvk-use-entrypoint-name -entry cs_select -stage compute -entry cs_vertices -stage compute \
  -o gen/cell_path_probe.spv
ls -l gen
