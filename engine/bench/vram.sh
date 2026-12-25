#!/bin/bash
# GPU memory of one stw process: the engine's own table by layer (settled and peak) and what the
# driver says for that process alone. Not a timing run.
#   tools/remote bench/vram.sh OUT_DIR NAME stw-flags...
set -uo pipefail
OUT=$1; N=$2; shift 2; mkdir -p "$OUT"
BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}
STW_GPU_MEM=60 STW_GPU_MEM_PEAK=12 tools/gpu-lock --shared bash -c '
  out=$1; shift
  timeout 300 "$@" > "$out.log" 2>&1 & p=$!
  : > "$out.smi"
  while kill -0 $p 2>/dev/null; do
    for q in $p $(pgrep -P $p); do nvidia-smi --query-compute-apps=pid,used_memory --format=csv,noheader,nounits | grep "^$q," ; done >> "$out.smi"
    echo "$(date +%s.%N) $(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits)" >> "$out.gpu"
    sleep 0.2
  done
  wait $p; echo "exit $?"' _ "$OUT/$N" "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw-$N" --warm "${WARM:-120}" "$@"
echo "$N: driver peak $(cut -d, -f2 "$OUT/$N.smi" | sort -n | tail -1) MiB, last $(tail -1 "$OUT/$N.smi" | cut -d, -f2) MiB"
grep -h "GPU memory" "$OUT/$N.log"
grep -h "wgpu error\|panicked\|WARNING" "$OUT/$N.log" | sort | uniq -c | head
python3 -c "from PIL import Image; Image.open('$OUT/raw-$N/shot-00000.ppm').save('$OUT/$N.jpg', quality=90)" && rm -f "$OUT/raw-$N/"*.ppm
