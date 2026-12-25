#!/bin/bash
# One binary, both grasses at the same poses: tools/remote bench/tuft_ab.sh OUT "views" [stw flags]
# STW_BUILD=1 builds first. Writes OUT/old, OUT/new and labelled sheets OUT/<view>-ab.jpg.
set -uo pipefail
OUT=$1; V=$2; shift 2
[ -n "${STW_BUILD:-}" ] && { bench/tuft_go.sh "" || exit 1; }
export NOBUILD=1 JOBS=1
RAW=/root/gb2raw/old STW_TUSSOCK=0 bench/grass_views.sh "$OUT/old" "$V" "$@"
RAW=/root/gb2raw/new STW_TUSSOCK=1 bench/grass_views.sh "$OUT/new" "$V" "$@"
grep -h "tussock library" /root/gb2raw/new/*/log.txt | head -2
for v in $V; do
  [ -f "$OUT/old/$v.jpg" ] && [ -f "$OUT/new/$v.jpg" ] && python3 bench/tuft_sheet.py "$OUT/old/$v.jpg" "$OUT/new/$v.jpg" "$OUT/$v-ab.jpg" 0,0,1920,1080 .8
done
