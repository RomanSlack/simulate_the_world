#!/bin/bash
# lane gi: close poses. bench/gi_set.sh OUT "names" [stw flags]; env passes through. JPG at full size.
cd "$(dirname "$0")/.."; OUT=$1; N=$2; shift 2; mkdir -p "$OUT"
P=40.701214,-111.858794; F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { n=$1; shift; r=$OUT/raw/$n; mkdir -p "$r"
  tools/gpu-lock --shared timeout 200 "$CARGO_TARGET_DIR/release/stw" --headless --no-hud --shots 0 --shots-dir "$r" --warm "${WARM:-150}" $F "$@" > "$r/log.txt" 2>&1 && ! grep -q "wgpu error" "$r/log.txt" || { echo "FAIL $n"; tail -4 "$r/log.txt" | cut -c1-400; return; }
  python3 -c "from PIL import Image; Image.open('$r/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$r"/*.ppm && echo "ok $n"; }
for n in $N; do case $n in
  ground) one ground --stand $P,156,-35 --utc 2012-06-25T21:00 "$@" & ;;
  owner) one owner --stand $P,156,2 --utc 2012-06-25T21:00 "$@" & ;;
  low) one low --stand $P,120,4 --utc 2012-06-26T01:45 "$@" & ;;
  mid) one mid --stand $P,250,-8 --utc 2012-06-25T17:00 "$@" & ;;
  trees) one trees --stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 "$@" & ;;
  air) one air --stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 "$@" & ;;
  forest) one forest --stand 40.6560,-111.7900,95,-4 --fov 50 --utc 2012-06-25T21:00 "$@" & ;;
  gully) one gully --stand 40.6560,-111.7900,95,2 --eye 60 --fov 20 --utc 2012-06-26T00:30 "$@" & ;;
esac; while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done; done; wait
