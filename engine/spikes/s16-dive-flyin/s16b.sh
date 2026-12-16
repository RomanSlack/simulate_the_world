#!/bin/bash
# S16b pod driver (through tools/remote, from the repo root): GPU segments of the dive below the
# valley floor. Every GPU run is a short shared-lock hold (frames are chunked by the caller).
#   s16b.sh build
#   s16b.sh s10 <outdir> [s10 s16b args]     S10 ground (fan site), PNG frames
#   s16b.sh s8  <outdir> [s8b s16b args]     S8b blade, PNG frames
set -e
R=$(pwd)
# S16B_SOFTWARE=1: llvmpipe on the pod's CPUs, no GPU lock (used when the GPU queue is blocked)
if [ -n "${S16B_SOFTWARE:-}" ]; then LOCK="nice -n 10"; else LOCK="$R/tools/gpu-lock --shared timeout 290"; fi
cmd=$1; shift
case $cmd in
  build)
    (cd spikes/s10-ground-surface && cargo build --release 2>&1 | grep -E '^(error|warning)' -A7 | head -30) || true
    (cd spikes/s8b-blade-realism && cargo build --release 2>&1 | grep -E '^(error|warning)' -A7 | head -30) || true
    ls -la $CARGO_TARGET_DIR/release/s10-ground-surface $CARGO_TARGET_DIR/release/s8b-blade-realism ;;
  s10)
    d=$1; shift
    cd spikes/s10-ground-surface
    S10_SUN=${S10_SUN:-15,288} $LOCK $CARGO_TARGET_DIR/release/s10-ground-surface s16b --site fan --opt 14334 --bake-q 1.05 --margin 512 --dir "$d" "$@" 2>&1 | grep -v adapter ;;
  s8)
    d=$1; shift
    cd spikes/s8b-blade-realism
    $LOCK $CARGO_TARGET_DIR/release/s8b-blade-realism s16b --microscope --dir "$d" "$@" 2>&1 | grep -E "s16b|error|panic" ;;
esac
