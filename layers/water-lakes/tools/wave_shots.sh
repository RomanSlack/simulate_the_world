#!/bin/bash
# Live-engine A/B stills of explicit lake waves (water-lakes-0005 step B): the same views
# with `water.waves` (default) and without (STW_LAKES_WAVES=0, statistical BRDF only),
# plus an animation strip. Run from the repo root on the GPU machine (pod:
# tools/remote layers/water-lakes/tools/wave_shots.sh OUT). One short shared GPU-lock
# hold per engine run. VIEWS limits the views; WIND="E,N" overrides the climatology.
set -euo pipefail
OUT=${1:-out/waves}
SIZE=${SIZE:-1280x720}
STW=${CARGO_TARGET_DIR:-target}/release/stw
UTC=${UTC:-2026-06-21T19:00}
VIEWS=${VIEWS:-gsl_wade utah_wade}
WENV=""; [ -n "${WIND:-}" ] && WENV="STW_LAKES_WIND=$WIND"
run() { # name shots extra-args...
  local name=$1 shots=$2; shift 2
  case " $VIEWS " in *" $name "*) ;; *) return 0 ;; esac
  for ab in ${AB:-on off}; do
    local env=$WENV; [ $ab = off ] && env="$env STW_LAKES_WAVES=0"
    env $env tools/gpu-lock --shared timeout 280 nice -n 19 "$STW" --headless --no-hud --size "$SIZE" --utc "$UTC" \
      --shots-dir "$OUT/${name}_$ab" --shots "$shots" "$@" 2>&1 | grep -E "waves for|lakes from|WARN|panick" || true
  done
}
# Standing in Gilbert Bay west of Antelope Island (eye 3 m above the bed, which is the
# flattened DEM water lowered 1.2 m), looking SSE toward the afternoon sun (glint side).
run gsl_wade 0,4,8,12,16,20 --warm 90 --eye 3 --stand 40.95,-112.35,150,-5
# Standing in northern Utah Lake (eye 3 m above the bed), looking SSE toward the sun.
run utah_wade 0,4,8,12,16,20 --warm 90 --eye 3 --stand 40.30,-111.83,150,-5
