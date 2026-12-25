#!/bin/bash
# Close conifer poses: tools/remote layers/trees-conifer/tools/near_shots.sh OUT WARM "name|stw flags" ...
# or named poses (noon low bark ...). BUILD=1 builds first.
set -uo pipefail
export CARGO_TARGET_DIR=${NEAR_TARGET:-/root/target/conifer-near-x} # /dev/shm is noexec
OUT=$(realpath -m "$1"); WARM=$2; shift 2; mkdir -p "$OUT"
if [ "${BUILD:-1}" = 1 ]; then CARGO_BUILD_JOBS=4 cargo build --release -p stw-app 2>&1 | grep -E "^(STW|error|warning: unused)|panicked|slangc failed|error\[|error:" -A12 | head -60; [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered" >&2; exit 1; }; fi
BIN=$CARGO_TARGET_DIR/release/stw
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
FULL="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
one() { local n=$1; shift; mkdir -p "$OUT/raw/$n"
  tools/gpu-lock --shared timeout 900 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/raw/$n" --warm $WARM $FULL "$@" > "$OUT/raw/$n/log.txt" 2>&1 || { echo "FAIL $n: $(tail -6 "$OUT/raw/$n/log.txt" | cut -c1-700)"; return; }
  python3 -c "from PIL import Image; Image.open('$OUT/raw/$n/shot-00000.ppm').save('$OUT/$n.jpg', quality=93)" && rm -f "$OUT/raw/$n/"*.ppm && echo "ok $n $(grep -a shoots: "$OUT/raw/$n/log.txt" | tail -1)"; }
for a in "$@"; do while [ "$(jobs -rp | wc -l)" -ge 3 ]; do wait -n; done; one "${a%%|*}" ${a#*|} & done; wait
