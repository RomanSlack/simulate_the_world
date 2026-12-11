#!/usr/bin/env bash
# S17 clean timing runs: no video, no readback, one exclusive gpu-lock per segment,
# GPU power state and clock sampled every 100 ms.
#   spikes/s17-orbit-to-rock/timing.sh [app|s10|both] [tag]
# 1. live engine: apps/stw headless on dive-orbit-to-summit, path frames 0 to 4328
#    (the app part of the video, dissolve included), one path frame per rendered frame.
# 2. S10b talus with the S17 camera (2.83 m to 1 mm, 1752 frames), 2 timed reps per
#    frame (max reported), 3 ms heater pass before each frame, as S10's bench.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
WHAT=${1:-both}; TAG=${2:-s17time}
LOCK=$PWD/tools/gpu-lock
STW=${STW_BIN:-target/release/stw}
S10=${S10_BIN:-/data/stw/s17/target/release/s10-ground-surface}
SMI='nvidia-smi --query-gpu=timestamp,pstate,clocks.gr,clocks.max.gr,utilization.gpu,power.draw,clocks_event_reasons.active --format=csv,noheader -lms 100'
mkdir -p out/s17 out/s10
echo "load: $(cut -d' ' -f1-3 /proc/loadavg)"
if [ "$WHAT" != s10 ]; then
  $LOCK bash -c "$SMI > out/s17/pstate-app-$TAG.csv & smi=\$!; \"\$@\" 2>&1 | grep -v '^stw: frame' | tail -40; kill \$smi" _ \
    nice -n 19 "$STW" --headless --path bench/paths/dive-orbit-to-summit.path.toml --frames 0:4328 --once --no-hud \
    --stats out/s17/app-$TAG.jsonl
fi
if [ "$WHAT" != app ]; then
  cd spikes/s10-ground-surface
  $LOCK bash -c "$SMI > ../../out/s10/pstate-talus-$TAG.csv & smi=\$!; \"\$@\" 2>&1 | grep -E '^(descent|s17)'; kill \$smi" _ \
    nice -n 19 "$S10" descent --site talus --tag "$TAG" --reps 2 --heat 3 --warm 4 --expo 0.2451 \
    --s17 --fov 60 --sun-el 27.6 --sun-az 237.4 --heading 90 --pitch0 -20 --pitch1 -30 --h0 2.83 --rate0 0.142 \
    --rate1 0.2 --ramp 3 --terr-max 2 --target-kind sand --opt 14334 --bake-q 1.05 --margin 512
fi
