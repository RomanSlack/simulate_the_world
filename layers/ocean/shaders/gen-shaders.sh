#!/usr/bin/env bash
# Compile the ocean Slang shaders to SPIR-V (ADR 0001: Slang -> SPIR-V -> naga).
# Outputs in shaders/gen/ are small and committed so the crate builds without Slang.
# Rerun after editing any .slang file here.
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p gen
"$SLANGC" -v
for probe in brdf_probe glint_scene; do
  "$SLANGC" "$probe.slang" -I . -target spirv -O2 -fvk-use-entrypoint-name \
    -entry cs_main -stage compute -o "gen/$probe.spv"
done
ls -l gen
