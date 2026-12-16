#!/bin/bash
# Live-engine A/B stills for the lakes (water-lakes-0003): the same views with and
# without `water.surface` lakes. Run from the repo root on the GPU machine (pod:
# tools/remote layers/water-lakes/tools/lake_shots.sh OUT). Each engine run is one short
# shared GPU-lock hold with a timeout. AB="on" skips the no-lakes arm; DEBUG=1 adds a
# water-fraction (magenta) arm; VIEWS limits the views (space-separated names).
set -euo pipefail
OUT=${1:-out/lakes}
SIZE=${SIZE:-1280x720}
STW=${CARGO_TARGET_DIR:-target}/release/stw
UTC=${UTC:-2026-06-21T19:00}
VIEWS=${VIEWS:-dive bench frary summit_tarns}
run() { # name extra-args...
  local name=$1; shift
  case " $VIEWS " in *" $name "*) ;; *) return 0 ;; esac
  local arms=${AB:-on off}; [ "${DEBUG:-0}" = 1 ] && arms="$arms debug"
  for ab in $arms; do
    local flag="" env=""; [ $ab = off ] && flag=--no-lakes; [ $ab = debug ] && env=STW_LAKES_DEBUG=1
    env $env tools/gpu-lock --shared timeout 280 nice -n 19 "$STW" --headless --no-hud --size "$SIZE" --utc "$UTC" $flag \
      --shots-dir "$OUT/${name}_$ab" "$@" 2>&1 | grep -E "lakes from|WARN|panick" || true
  done
}
# The Dive (100 path frames per second): 1,260 km (1300) down to about 20 km (2200).
run dive --path dive-orbit-to-valley-wgs84 --warm 48 --shots 1300,1500,1700,1850,2000,2100,2200
# Ensign Peak bench (40.797 N 111.889 W) looking WNW over the lake, eye height.
run bench --warm 90 --stand 40.7969,-111.8888,290,-2 --shots 0
# Frary Peak, Antelope Island, looking SSW over Gilbert Bay toward the noon sun (glint).
run frary --warm 90 --stand 40.9710,-112.2150,200,-8 --shots 0
# Broads Fork Twin Peaks summit looking ENE to the Lake Blanche tarns (2.5 to 3 km).
run summit_tarns --warm 120 --stand 40.5946,-111.7251,62,-14 --shots 0
