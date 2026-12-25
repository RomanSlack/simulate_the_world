#!/bin/bash
# On the pod: compile the parity kernel, build stw, render the poses with both cumulus methods, make a sheet.
# tools/remote layers/clouds/tools/photo/b2.sh OUT_DIR names...   (NEW_ONLY=1: ADR 0169 only)
o=$1; shift
SLANGC=$(ls -d /workspace/stw/tools/slang/*/bin/slangc /data/stw/tools/slang/*/bin/slangc 2>/dev/null | head -1)
SLANGC=$SLANGC layers/clouds/gen-shaders.sh > /dev/null || echo "no parity kernel"
touch layers/clouds/shaders/*.slang layers/clouds/src/*.rs
SLOT=; [ -x /root/l2/l2slot ] && SLOT=/root/l2/l2slot
$SLOT env CARGO_BUILD_JOBS=3 cargo build --release -p stw-app > "/tmp/clouds-b2-build.log" 2>&1 || { grep -A8 -E '^error' /tmp/clouds-b2-build.log | head -60; exit 1; }
[ $# -eq 0 ] || JOBS=2 layers/clouds/tools/photo/ab.sh "$o" "$@"
[ -n "${NO_SHEET:-}" ] || python3 layers/clouds/tools/photo/sheet.py "$o/sheet.jpg" "$o" "$@"
