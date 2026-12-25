#!/bin/bash
# Several short renders in ONE shared lock hold (keep it near a minute). Reads a job file:
# each line: NAME BINARY [ENV=..] -- flags. Usage: light_batch.sh OUT JOBFILE
set -uo pipefail
cd "$(dirname "$0")/.."
if [ "${3:-}" != inner ]; then mkdir -p "$1/raw"; exec tools/gpu-lock --shared "$0" "$1" "$2" inner; fi
t0=$SECONDS
while read -r n b rest; do
  [ -n "$n" ] || continue
  mkdir -p "$1/raw/$n"; read -ra E <<< "${rest%%-- *}"; read -ra F <<< "${rest#*-- }"
  [[ " ${F[*]} " == *" --shots "* ]] || F+=(--shots 0)
  env STW_NOOP=1 STW_DUMP_LIGHT=2 "${E[@]}" timeout ${T:-60} "$b" --headless --no-hud --shots-dir "$1/raw/$n" "${F[@]}" < /dev/null > "$1/raw/$n/log.txt" 2>&1 || echo "FAIL $n"
done < "$2"
echo "hold $((SECONDS-t0)) s"
