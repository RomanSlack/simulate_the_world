#!/usr/bin/env bash
# Compile the planet-shape Slang shaders to SPIR-V (ADR 0001: Slang -> SPIR-V -> naga).
# Outputs in shaders/gen/ are small and committed so the crate builds without Slang.
# Rerun after editing any .slang file here.
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p gen
"$SLANGC" -v
"$SLANGC" rel_offset_probe.slang -I . -target spirv -O2 -fvk-use-entrypoint-name \
  -entry cs_main -stage compute -o gen/rel_offset_probe.spv
"$SLANGC" geoid_probe.slang -I . -target spirv -O2 -fvk-use-entrypoint-name \
  -entry cs_main -stage compute -o gen/geoid_probe.spv
ls -l gen
