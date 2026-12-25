#!/bin/bash
# Live-engine render of a bench/mountains view at its solved pose and time (runs on the pod via
# tools/remote; see run.sh). Usage: bench/mountains/render.sh VIEW OUT_DIR [extra stw flags...]
set -euo pipefail
V=$1; OUT=$(realpath -m $2); shift 2
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || [ "${PIPESTATUS[0]}" = 0 ]
BIN=$CARGO_TARGET_DIR/release/stw
ARGS=$(python3 - "$V" <<'PY'
import json, sys
v = json.load(open("bench/mountains/views.json"))[sys.argv[1]]
p = v["pose"]
W, H = v["size"]
print(f'--stand {p["lat"]:.6f},{p["lon"]:.6f},{p["heading_true"]:.3f},{p["pitch"]:.3f}\n--eye {p["hag"]:.2f}\n'
      f'--fov {p["fov_v_deg"]:.4f}\n--size {W}x{H}\n--utc {v["utc"]}'
      + (f'\n--aod {v["aod550"]}' if "aod550" in v else ''))  # photo-day aerosol (ADR 0035)
PY
)
# stw rejects a repeated flag, so each default yields to a caller-given flag (as tools/valley-view-live).
given=" $* "
D=()
add() { case "$given" in *" $1 "*) ;; *) D+=("$@") ;; esac; }
add --materials analytic; add --trees; add --forest; add --rock; add --warm 400
# camera-neutral scoring (ADR 0035): the camera's photo signature (camera-optics-0015: lens PSF,
# lateral CA, glare, sharpening, processed noise, lens falloff) is off unless the caller asks for it
# (`--photo-camera` keeps it on: renders the camera as the owner sees it)
A=(); for x in "$@"; do [ "$x" = --photo-camera ] || A+=("$x"); done
case "$given" in *" --clean-camera "*|*" --photo-camera "*) ;; *) D+=(--clean-camera) ;; esac
set -- "${A[@]}"
while read -r f val; do add "$f" "$val"; done <<< "$ARGS"
ARGS=$(printf '%s\n' "$ARGS" | tr '\n' ' ')
export STW_TERRAIN_PAGES=${STW_TERRAIN_PAGES:-$STW_DATA/derived/terrain/v4}
mkdir -p "$OUT"
tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT" "${D[@]}" "$@" > "$OUT/log.txt" 2>&1 || { echo "render failed"; tail -5 "$OUT/log.txt"; exit 1; }
echo "$V rendered: $ARGS $*"
# PAIRS=1: the auxiliary buffers the app can dump today, same pose (refs/pairs; the app has no G-buffer dump:
# no depth, normal, albedo or material-id output, so these debug views stand in)
if [ "${PAIRS:-0}" = 1 ]; then
  for aux in "levels --debug-levels" "rock_cover --rock-debug" "rock_coverage --rock-coverage" "sun_vis --sun-vis-debug combined" \
             "sky_vis --sky-vis-debug" "no_albedo --no-albedo" "stand_cover ENV:STW_STAND_DEBUG=1"; do
    n=${aux%% *}; f=${aux#* }; mkdir -p "$OUT/aux/$n"
    if [[ $f == ENV:* ]]; then E=${f#ENV:}; F=""; else E="STW_NOOP=1"; F=$f; fi
    env $E tools/gpu-lock --shared timeout 300 "$BIN" --headless --no-hud --shots 0 --shots-dir "$OUT/aux/$n" "${D[@]}" $F "$@" > "$OUT/aux/$n/log.txt" 2>&1 || echo "aux $n failed"
  done
fi
