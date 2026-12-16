#!/bin/bash
# Pod driver (through tools/remote, from the repo root):
#   tools/remote spikes/s16-dive-flyin/run.sh render --tag T [render args]   CPU only, no GPU lock
#   tools/remote spikes/s16-dive-flyin/run.sh display --tag T                observer on llvmpipe (no GPU)
#   tools/remote spikes/s16-dive-flyin/run.sh encode T FPS [CRF]             PNG frames -> $STW_DATA/spikes/s16/T.mp4
# Frames: $STW_DATA/spikes/s16/<T>/f#####.{rgbh,json}, png/f#####.png (rerun skips existing).
set -e
export RAYON_NUM_THREADS=${RAYON_NUM_THREADS:-14}
cmd=$1; shift
(cd spikes/s16-dive-flyin && cargo build --release 2>&1 | grep -E '^(error|warning)' -A7 | head -60) || true
B=$CARGO_TARGET_DIR/release/s16-dive-flyin
case $cmd in
  render) nice -n 19 "$B" render "$@" 2>&1 | grep -v '^row' ;;
  display) S16_SOFTWARE=1 "$B" display "$@" ;;
  encode)
    tag=$1; fps=$2; crf=${3:-20}
    D=$STW_DATA/spikes/s16/$tag/png
    ffmpeg -y -loglevel error -framerate "$fps" -i "$D/f%05d.png" -c:v libx264 -preset slow -crf "$crf" -pix_fmt yuv420p -movflags +faststart "$STW_DATA/spikes/s16/$tag.mp4"
    ls -la "$STW_DATA/spikes/s16/$tag.mp4" ;;
  *) "$B" "$cmd" "$@" ;;
esac
