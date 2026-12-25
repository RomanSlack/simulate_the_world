#!/bin/bash
# Pod: soil-lab without and with the ground history (ADR 0182) at the same views. Not the engine.
# history_lab.sh OUT view...   Raw images stay in a new folder under /root.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"   # a folder outside the worktree survives the next sync
for on in 0 1; do
  R=$(mktemp -d /root/histlab.XXXX)
  STW_GROUND_HISTORY=$on tools/gpu-lock --shared timeout 100 "$CARGO_TARGET_DIR/release/soil-lab" "$R" "$@" 2>&1 | tail -30
  python3 -c "
import glob,os
from PIL import Image
for f in glob.glob('$R/*.ppm'): Image.open(f).save('$OUT/'+os.path.basename(f)[:-4]+'-h$on.jpg',quality=92)"
done
