#!/usr/bin/env bash
# Engine images of other configurations against an existing reference ladder (no reference work):
#   ./engcfg.sh <ref ladder out dir> <dists> <name> "<engine args>" [<name> "<engine args>"]...
# Each configuration gets <ref dir>-<name>/ladder with the reference files copied in; one short shared hold each.
set -euo pipefail
cd "$(dirname "$0")"
BIN=${BIN:-${CARGO_TARGET_DIR:-/data/stw/cargo-target/meadow2}/release/s13b-meadow}
LOCK=/home/roman/simulate_the_world/tools/gpu-lock
REF=$1; DISTS=$2; shift 2
while [ $# -gt 0 ]; do
  name=$1; args=$2; shift 2
  dst="$REF-$name"
  mkdir -p "$dst/ladder"
  cp "$REF"/structure.* "$dst"/
  cp "$REF"/ladder/*-ref.f32 "$REF"/ladder/*.json "$dst"/ladder/
  # shellcheck disable=SC2086
  S13_OUT="$dst" $LOCK --shared timeout 280 "$BIN" ladder --suns a --obs cam --dists "$DISTS" --res 1920x1080 --budget 0 --eng $args 2>&1 | grep -E "panic|rror" || true
  echo "$dst"
done
