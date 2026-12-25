#!/bin/bash
# Which layer moves on its own? Two slow 60 frame flights, once whole and once without each layer (README.md, "Rest per layer").
#   STW_REMOTE_WT=/root/wt tools/remote bench/motion/layers.sh OUT_DIR [clip:run ...]
# Needs an stw built with swarm/flight's bench/flight/patch.py (raw frame dumps); BIN picks the binary. Calm air unless the run is "windy".
set -uo pipefail
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"; BIN=${BIN:-$CARGO_TARGET_DIR/release/stw}; D=bench/motion
RUNS=("$@"); [ ${#RUNS[@]} -gt 0 ] || RUNS=(owner:full owner:repeat owner:windy owner:grass owner:flowers owner:steppe owner:shrubs owner:trees owner:clouds owner:near
  olympus:full olympus:repeat olympus:trees olympus:forest olympus:shrubs olympus:grass olympus:rock olympus:talus olympus:alpine olympus:clouds olympus:near)
one() { # clip run
  local clip=$1 run=$2 o=$OUT/$1-$2 path utc e=(STW_WIND=0,0); mkdir -p "$o"
  case $clip in
    owner) path=$D/slow-walk.path.toml utc=2012-06-25T21:00 ;;
    meadow) path=$D/slow-meadow.path.toml utc=2012-07-19T18:30 ;;
    olympus) path=$D/slow-olympus.path.toml utc=2012-06-26T00:30 ;;
  esac
  local f=" --clouds --clouds-profile valley-view --trees --grass --shrubs --rock --forest --materials analytic --sky-vis --near-shadows --aod 0.05 --wb scene --response dorf --no-vignetting "
  case $run in
    windy) e=() ;;
    gradual) e+=(STW_FLOWERS_GRADUAL=1) ;;
    grass|shrubs|trees) f=${f/ --$run / } ;;
    rock|forest) f=${f/ --$run / --no-$run } ;;
    clouds) f=${f/ --clouds --clouds-profile valley-view / } ;;
    near) f=${f/ --near-shadows / --no-near-shadows } ;;
    flowers) f="$f --no-flowers" ;;
    steppe) e+=(STW_STEPPE=0) ;;
    talus) e+=(STW_TALUS=0) ;;
    alpine) e+=(STW_ALPINE=0) ;;
  esac
  # shellcheck disable=SC2086
  tools/gpu-lock --shared env "${e[@]}" STW_FLIGHT="$clip=$path,0,181,3" STW_FLIGHT_OUT="$o" STW_FLIGHT_WARM="${WARM:-120}" timeout 400 "$BIN" --headless --no-hud --size 1920x1080 $f --taa on --utc $utc ${EXTRA:-} > "$o/log.txt" 2>&1 \
    && echo "ok $clip $run" || echo "FAIL $clip $run: $(tail -3 "$o/log.txt" | cut -c1-300)"
}
for r in "${RUNS[@]}"; do one "${r%%:*}" "${r#*:}"; done
