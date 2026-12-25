#!/bin/bash
# Live-engine stills of bare ground, 5 cm to 20 m, on different soils. One start of stw per time
# of day (--poses). Runs on the pod: soil_views.sh OUT afternoon|low|morning [stw flags]
# Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); SET=$2; shift 2; mkdir -p "$OUT"
R=$(mktemp -d /root/soilraw.XXXX)
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
case $SET in
afternoon) UTC=2012-06-25T21:00; V="valley-eye 40.701214,-111.858794,156,-35,1.7,45
valley-knee 40.701214,-111.858794,156,-45,0.5,50
valley-hand 40.701214,-111.858794,156,-55,0.12,50
owner 40.701214,-111.858794,156,2,1.7,40
bench-eye 40.706,-111.79,120,-35,1.7,45
playa-eye 40.77345,-112.13663,200,-30,1.7,45
sand-eye 40.5527,-111.826,200,-35,1.7,45
mountain-eye 40.605,-111.7215,150,-35,1.7,45";;
low) UTC=2012-06-26T01:30; V="valley-low 40.701214,-111.858794,240,-20,1.7,50
bench-low 40.706,-111.79,240,-20,1.7,50
bench-knee-low 40.706,-111.79,200,-40,0.5,50
playa-low 40.77345,-112.13663,300,-14,1.7,50
playa-knee-low 40.77345,-112.13663,200,-45,0.5,50
sand-low 40.5527,-111.826,240,-20,1.7,50";;
esac
names=($(echo "$V" | cut -d' ' -f1)); poses=()
while read -r name p; do IFS=, read -r la lo he pi eye fov <<< "$p"; poses+=("$name:$la,$lo,$he,$pi:$eye:$fov"); done <<< "$V"
tools/gpu-lock --shared timeout 300 "${STW_BIN:-$CARGO_TARGET_DIR/release/stw}" --headless --no-hud --shots 0 --shots-dir "$R" --size 1280x720 \
  --warm "${WARM:-60}" $FULL --stand "$la,$lo,$he,$pi" --utc "$UTC" --poses "$(IFS=';'; echo "${poses[*]}")" "$@" > "$R/log.txt" 2>&1
grep -m1 -A6 "wgpu error\|panicked" "$R/log.txt" | cut -c1-900
for n in "${names[@]}"; do
  f="$R/$n-shot-00000.ppm"
  [ -f "$f" ] && python3 -c "from PIL import Image; Image.open('$f').save('$OUT/$n.jpg', quality=92)" && echo "ok $n"
done
grep -o '"soil.detail": {[^}]*}' "$R/log.txt"; python3 - "$R/log.txt" <<'P'
import sys,re
t=open(sys.argv[1]).read()
for n in ("soil.detail","app.surface_resolve","grass"):
    m=re.search(r'"%s": \{\s*"max": ([\d.]+),\s*"p50": ([\d.]+)'%re.escape(n),t)
    if m: print(n,"p50 ms",m[2],"(shared GPU, indicative)")
P
rm -rf "$R"
