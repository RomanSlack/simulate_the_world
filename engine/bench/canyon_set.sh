#!/bin/bash
# Canyon floor transfer test (lane canyon): three standpoints on Big Cottonwood Creek near
# 40.6294 N 111.7393 W. creek: in the channel looking upstream; bank: beside the water, looking
# across and up the creek; slope: about 100 m up the oak side, looking down on the creek and the
# fir side. Runs on the pod: tools/remote bench/canyon_set.sh OUT_DIR [extra stw flags...]
# ONLY="creek bank" picks views. Shared GPU lock, no timing claims.
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release/stw
FULL="--clouds --trees --grass --shrubs --rock --forest --rivers --materials analytic"
one() {
  local n=$1; shift
  case " ${ONLY:-$n} " in *" $n "*) ;; *) return ;; esac
  mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm "${WARM:-120}" --utc "${UTC:-2012-06-25T20:00}" $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 \
    || { echo "FAIL $n: $(tail -2 "$OUT/raw/$n/log.txt" | tr '\n' ' ' | cut -c1-300)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=92)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n"
}
par() { while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done; }
par; one creek --stand 40.629371,-111.739258,87,2 --eye 1.3 "$@" &
par; one bank --stand 40.629290,-111.739258,60,-6 --eye 1.7 "$@" &
par; one slope --stand 40.630270,-111.739258,170,-14 --eye 1.7 "$@" &
par; one floor --stand 40.629250,-111.739100,110,-25 --eye 1.6 "$@" &
wait
