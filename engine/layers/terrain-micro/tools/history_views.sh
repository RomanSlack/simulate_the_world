#!/bin/bash
# Pod: live-engine stills of the ground 0 to 40 m from the eye, for ADR 0182.
# history_views.sh OUT [valley|bench|...]   STW_GROUND_HISTORY=0|1 picks the soil's own patches or the history.
# Shared GPU lock, no timing claims. One start of stw per place.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794; Q=40.706000,-111.790000
for place in "${@:-valley}"; do
  case $place in
  valley) L=$P; UTC=2012-06-25T21:00; V="owner-ground:$P,156,-35:1.7:45;sage-down:$P,120,-45:1.2:45;walk:$P,156,-14:1.7:45";;
  bench)  L=$Q; UTC=2012-06-25T21:00; V="grass-down:$Q,120,-45:1.2:45;bench-eye:$Q,120,-22:1.7:45";;
  low)    L=$P; UTC=2012-06-26T01:30; V="valley-low:$P,240,-25:1.7:50";;
  hand)   L=$P; UTC=2012-06-25T21:00; V="hand:$P,120,-55:0.45:45";;
  esac
  R=$(mktemp -d /root/histraw.XXXX)
  tools/gpu-lock --shared timeout 400 "$BIN" --headless --no-hud --shots 0 --shots-dir "$R" --size "${SIZE:-1600x900}" --warm "${WARM:-120}" \
    $FULL --stand "$L,156,-35" --utc $UTC --poses "$V" > "$R/log.txt" 2>&1 || tail -3 "$R/log.txt" | cut -c1-400
  grep -m1 -A6 "wgpu error\|panicked" "$R/log.txt" | cut -c1-900
  for f in "$R"/*-shot-00000.ppm; do
    n=$(basename "$f" -shot-00000.ppm)
    python3 -c "from PIL import Image; Image.open('$f').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
  done
  python3 - "$R/log.txt" <<'P'
import sys,re
t=open(sys.argv[1]).read()
for n in ("soil.detail","app.surface_resolve","grass"):
    m=re.search(r'"%s": \{\s*"max": ([\d.]+),\s*"p50": ([\d.]+)'%re.escape(n),t)
    if m: print(n,"p50 ms",m[2],"max",m[1],"(shared GPU, indicative)")
P
done
