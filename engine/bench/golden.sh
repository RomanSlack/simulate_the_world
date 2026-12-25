#!/bin/bash
# lane goldenhour: low sun poses, on the pod. bench/golden.sh OUT "names" [stw flags]; env passes through.
# Sun on 2012-06-26 at the valley (UTC): 02:20 about 7 deg, 02:40 about 3.5 deg, sunset 03:02, azimuth 295 to 301.
cd "$(dirname "$0")/.."; OUT=$1; N=$2; shift 2; mkdir -p "$OUT"
P=40.701214,-111.858794; F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
U=${UTC:-2012-06-26T02:20}
one() { n=$1; shift; r=$OUT/raw/$n; mkdir -p "$r"
  tools/gpu-lock --shared timeout 600 "${BIN:-$CARGO_TARGET_DIR/release/stw}" --headless --no-hud --shots 0 --shots-dir "$r" --warm "${WARM:-120}" $F "$@" > "$r/log.txt" 2>&1 && ! grep -q "wgpu error" "$r/log.txt" || { echo "FAIL $n"; tail -4 "$r/log.txt" | cut -c1-400; return; }
  python3 -c "from PIL import Image; Image.open('$r/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$r"/*.ppm && echo "ok $n"; }
for n in $N; do case $n in
  sun) one sun --stand $P,297,4 --utc $U "$@" & ;;            # home, into the sun
  away) one away --stand $P,117,3 --utc $U "$@" & ;;          # home, sun behind
  side) one side --stand $P,20,3 --utc $U "$@" & ;;           # home, light raking from the left
  olympus) one olympus --stand 40.6886,-111.8238,130,9 --fov 30 --utc $U "$@" & ;;
  edge) one edge --stand 40.6560,-111.7900,297,2 --fov 50 --utc ${EU:-2012-06-26T01:30} "$@" & ;;
  creek) one creek --stand $P,297,1 --fov 15 --utc $U "$@" & ;;
  dawn) one dawn --stand $P,62,4 --utc 2012-06-25T12:50 "$@" & ;;
  noon) one noon --stand $P,156,2 --utc 2012-06-25T21:00 "$@" & ;;
  *) one "$n" ${!n} "$@" & ;;                                 # pose from the environment variable of that name
esac; while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done; done; wait
