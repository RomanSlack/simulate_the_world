#!/bin/bash
# Oak brush as leaves, as crowns of the walk and as the far mean, on one plane and in one light (CPU).
# Usage (engine/): layers/shrubs/tools/agree/run.sh [view down angle] [slope] [near|far|all|test] [seeds] > table.csv
set -euo pipefail
T=$(cd "$(dirname "$0")" && pwd); L=$(cd "$T/../../.." && pwd)
S=${SLANGC:-$(ls -d "${STW_DATA:-/data/stw}"/tools/slang/*/bin/slangc | head -1)}
O=${AGREE_OUT:-$(mktemp -d)}; mkdir -p "$O/inc"
cp "$T/eco_stub.slang" "$O/inc/ecology.slang"
# debug view 6: the canopy's share of the pixel in the statistics (debug views only, the picture is untouched)
sed 's|: dbg == 4u ? a_gap \* 4.0 :|: dbg == 6u ? float3(cs_v, cs_v, cs_v) : dbg == 7u ? float3(dbg_h, dbg_h, dbg_h) : dbg == 4u ? a_gap * 4.0 :|' "$L/shrubs/shaders/shrubs.slang" > "$O/inc/shrubs.slang"
sed -i -e 's|float crown_px = -1.0;|float crown_px = -1.0, dbg_h = 0.0;|; s|crown_px = 1.0;|crown_px = 1.0; dbg_h = hh;|' -e "s|\"\.\./\.\./|\"$L/|" "$O/inc/shrubs.slang"
if [ -n "${TUNE:-}" ]; then # constants from T1..T7 at run time, to try values without a compile
  sed -i -e "s#^static const float SHADE_SCATTER = .*#\#define SHADE_SCATTER asfloat(F.off[7].x)#" -e "s#^static const float MEAN_SCATTER = .*#\#define MEAN_SCATTER asfloat(F.off[7].z)#" -e "s#^static const float OPENING_M = .*#\#define OPENING_M asfloat(F.off[7].y)#" "$O/inc/shrubs.slang"
  sed -e "s#^static const float CANOPY_DEPTH = .*#\#define CANOPY_DEPTH F.sun_w.w#" -e "s#^static const float CANOPY_ABOVE = .*#\#define CANOPY_ABOVE frac(F.sky_w.w * 8.0)#" -e "s#^static const float LEAF_SKY = .*#\#define LEAF_SKY (floor(F.sky_w.w * 8.0) * 0.25)#" -e "s#^static const float LEAF_FILL = .*#\#define LEAF_FILL F.sun.w#" -e "s|\"../../|\"$L/|" "$L/shrubs/shaders/near.slang" > "$O/inc/near.slang"
fi
grep -q 'dbg_h = hh' "$O/inc/shrubs.slang"; grep -q 'dbg == 6u' "$O/inc/shrubs.slang"
I=(-I "$O/inc" -I "$L/ecology/shaders" -I "$L/shrubs/shaders" -I "$L/procgen-core/shaders" -I "$L/geology/shaders")
"$S" "$T/surface_probe.slang" -target cpp -entry shrubs_main -stage compute -entry probe_crowns -stage compute "${I[@]}" -o "$O/surface.cpp" 2> "$O/slang.log" || { cat "$O/slang.log"; exit 1; }
"$S" "$T/near_probe.slang" -target cpp -entry probe_vs -stage compute -entry probe_fs -stage compute "${I[@]}" -o "$O/near.cpp" 2>> "$O/slang.log" || { cat "$O/slang.log"; exit 1; }
sed -i '/slang-cpp-prelude/d' "$O/surface.cpp" "$O/near.cpp" # once, outside the namespaces
g++ -O1 -w -DCURED="${CURED:-0.3}" -I "$(dirname "$S")/../include" -I "$O" "$T/agree.cpp" -o "$O/agree" >&2
# the 12 lights and cells (LIGHTS: some of them) beside each other, printed in order
printf "%s\n" ${LIGHTS:-0 1 2 3 4 5 6 7 8 9 10 11} | xargs -P "${JOBS:-6}" -I{} sh -c 'timeout 1200 nice "$0" "$1" "$2" "$3" "$4" {} > "$0.{}.csv"' "$O/agree" "${1:-8}" "${2:-15}" "${3:-all}" "${4:-2}"
for k in ${LIGHTS:-0 1 2 3 4 5 6 7 8 9 10 11}; do cat "$O/agree.$k.csv"; done
