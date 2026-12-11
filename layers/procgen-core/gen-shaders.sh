#!/usr/bin/env bash
# Compile the procgen-core Slang kernels to SPIR-V (ADR 0001: Slang -> SPIR-V -> naga).
# Outputs go to shaders/gen/ and are committed, so the crate builds and tests
# without Slang installed. tests/shader_gen.rs fails if they go stale.
set -euo pipefail
cd "$(dirname "$0")"
SLANGC="${SLANGC:-/data/stw/tools/slang/2026.23.1/bin/slangc}"
mkdir -p shaders/gen
compile() { # file entry
  "$SLANGC" "shaders/$1.slang" -entry "$2" -stage compute -target spirv -O2 -fvk-use-entrypoint-name -o "shaders/gen/$1.spv"
}
compile test_keys keys_main
for extra in test_seeds:seeds_main test_noise:noise_main test_noise3:noise3_main bench_noise:bench_main test_place:place_main; do
  f="${extra%%:*}"; e="${extra##*:}"
  [ -f "shaders/$f.slang" ] && compile "$f" "$e"
done
ls -l shaders/gen
