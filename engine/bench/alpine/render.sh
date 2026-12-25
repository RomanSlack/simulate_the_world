#!/bin/bash
# Live-engine render of a bench/alpine view at its solved pose and time (runs on the pod via
# tools/remote; see run.sh). Usage: bench/alpine/render.sh VIEW[,VIEW...] OUT_DIR [extra stw flags...]
# Same defaults as bench/mountains/render.sh, with --warm 400 (horizon pages need about 400 frames
# to finish their cast shadows, lighting-gi-0014).
set -euo pipefail
V=$1; OUT=$(realpath -m $2); shift 2
[ -n "${NOBUILD:-}" ] || cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || { [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered" >&2; exit 1; }; }
BIN=$CARGO_TARGET_DIR/release/stw
ARGS=$(python3 - "$V" <<'PY'
import json, sys
V = json.load(open("bench/alpine/views.json"))
v, *more = [V[x] for x in sys.argv[1].split(",")]
p = v["pose"]
assert all(m["utc"][:12] == v["utc"][:12] and m["size"] == v["size"] for m in more), "one run: same hour and size"
import os
q = float(os.environ.get("SCALE", "1"))
W, H = (int(x * q) for x in v["size"])
print(f'--stand {p["lat"]:.6f},{p["lon"]:.6f},{p["heading_true"]:.3f},{p["pitch"]:.3f}\n--eye {p["hag"]:.2f}\n'
      f'--fov {p["fov_v_deg"]:.4f}\n--size {W}x{H}\n--utc {v["utc"]}'
      + (f'\n--aod {v["aod550"]}' if "aod550" in v else '')
      + f'\n--shots {",".join(str(1000 * k + 500) for k in range(len(more) + 1))}'
      + '\n--stops ' + ";".join(",".join(str(x["pose"][k]) for k in ("lat", "lon", "heading_true", "pitch", "hag", "fov_v_deg")) for x in [v, *more]))
PY
)
given=" $* "
D=()
add() { case "$given" in *" $1 "*) ;; *) D+=("$@") ;; esac; }
add --materials analytic; add --warm 400
for f in --trees --forest --rock --shrubs --grass --clouds; do add $f; done
while read -r f val; do add "$f" "$val"; done <<< "$ARGS"
# v2: tarns over the whole lidar region
export STW_WATER_LAKES=${STW_WATER_LAKES:-$STW_DATA/derived/water-lakes/v3}
mkdir -p "$OUT"
tools/gpu-lock --shared timeout -k 10 900 "$BIN" --headless --no-hud --shots-dir "$OUT" "${D[@]}" "$@" > "$OUT/log.txt" 2>&1 || { echo "render failed"; tail -5 "$OUT/log.txt"; exit 1; }
echo "$V rendered: $(printf '%s ' "${D[@]}") $*"
