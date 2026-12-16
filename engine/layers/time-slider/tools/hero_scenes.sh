#!/bin/bash
# Hero scenes (ADR 0039 scenes.toml): one headless still each, plus a live F1-F3 jump check.
# Run through tools/remote. Usage: hero_scenes.sh OUT [SIZE] [scene ...]
set -uo pipefail
OUT=${1:-out/hero}; SIZE=${2:-960x540}; shift 2 || true
SCENES=("$@"); [ ${#SCENES[@]} -eq 0 ] && SCENES=(blanche-golden gsl-sunset wasatch-alpenglow)
mkdir -p $OUT
CARGO_BUILD_JOBS=32 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A7
BIN=$CARGO_TARGET_DIR/release/stw
F=(--clouds --trees --grass --materials analytic)
for s in "${SCENES[@]}"; do
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --scene $s "${F[@]}" --size $SIZE --shots 0 --warm 400 --stats $OUT/$s.jsonl --shots-dir $OUT/$s > $OUT/$s.log 2>&1 || echo "$s failed"
  grep -E "stand at|shot 0|panick" $OUT/$s.log | cut -c1-200
done
if [ -n "${JUMP:-}" ]; then
  printf '1.0 key f1 down\n1.1 key f1 up\n5.0 key f2 down\n5.1 key f2 up\n9.0 key f3 down\n9.1 key f3 up\n13.0 quit\n' > $OUT/jump.script
  tools/gpu-lock --shared timeout -k 10 300 $BIN --headless "${F[@]}" --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --size 960x540 --input-script $OUT/jump.script --record $OUT/jump.mp4 --record-width 640 > $OUT/jump.log 2>&1 || echo "jump failed"
  grep -E "scene|stand at|season|panick" $OUT/jump.log | cut -c1-200
fi
