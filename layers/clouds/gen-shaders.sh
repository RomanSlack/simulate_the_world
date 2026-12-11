#!/usr/bin/env bash
# Compile the clouds Slang kernels to SPIR-V (ADR 0001: Slang -> SPIR-V -> naga).
# Outputs go to shaders/gen/ and are committed, so the crate builds and tests without Slang.
# tests/shader_gen.rs fails if they go stale.
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p shaders/gen
"$SLANGC" shaders/test_density.slang -entry density_main -stage compute -target spirv -O2 \
  -fvk-use-entrypoint-name -o shaders/gen/test_density.spv
ls -l shaders/gen
