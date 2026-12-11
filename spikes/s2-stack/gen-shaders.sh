#!/usr/bin/env bash
# Compile shaders/terrain.slang to WGSL and SPIR-V with slangc.
# Outputs go to shaders/gen/ (small, committed so the spike builds without Slang).
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p shaders/gen
"$SLANGC" -v
"$SLANGC" shaders/terrain.slang -entry main -stage compute -target wgsl -o shaders/gen/terrain_slang.wgsl
"$SLANGC" shaders/terrain.slang -entry main -stage compute -target spirv -O2 -o shaders/gen/terrain_slang.spv
ls -l shaders/gen
