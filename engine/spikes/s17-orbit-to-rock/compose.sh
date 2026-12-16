#!/usr/bin/env bash
# S17: join the live-engine recording (orbit to about 2.8 m) and the S10 talus
# descent (2.8 m to 1 mm) with a labelled 1 s cross-dissolve, 1080p at 100 fps.
#   ./compose.sh APP.mp4 S10.mp4 OUT.mp4 [video kbit/s, default 6000]
# The dissolve runs over app frames 4228 to 4328 (42.28 to 43.28 s); S10's frame 0
# is app frame 4228 (same camera height, matched at frame 4278 = S10 frame 50).
set -euo pipefail
APP=$1; S10=$2; OUT=$3; RATE=${4:-6000}
T0=42.28; T1=43.28
FONT=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
box="fontfile=$FONT:fontsize=26:fontcolor=white:box=1:boxcolor=black@0.45:boxborderw=10:x=28:y=h-62"
lab1="Live engine (apps/stw), real time\\: real Wasatch terrain to 1 m lidar, sky, sun 2026-10-01 22\\:30 UTC, auto exposure"
lab2="Seam\\: 1 s cross-dissolve, live engine to S10b talus ground (view, sun and exposure matched)"
lab3="S10b ground renderer (talus from measured soil data), real-time capable\\: 2.8 m to 1 mm"
FC="[0:v]trim=end_frame=4328,setpts=PTS-STARTPTS,fps=100,settb=1/100,format=yuv420p[a];\
[1:v]setpts=PTS-STARTPTS,fps=100,settb=1/100,format=yuv420p[b];\
[a][b]xfade=transition=fade:duration=1:offset=$T0,\
drawtext=$box:text='$lab1':enable='lt(t,$T0)',\
drawtext=$box:text='$lab2':enable='between(t,$T0,$T1)',\
drawtext=$box:text='$lab3':enable='gt(t,$T1)'[v]"
P=$(mktemp -d)
for pass in 1 2; do
  dst=$OUT; [ $pass = 1 ] && dst=/dev/null
  nice -n 19 ffmpeg -loglevel error -y -i "$APP" -i "$S10" -filter_complex "$FC" -map "[v]" -an \
    -c:v libx264 -preset slow -b:v ${RATE}k -maxrate $((RATE * 3 / 2))k -bufsize $((RATE * 2))k \
    -pass $pass -passlogfile "$P/x264" -threads 4 -pix_fmt yuv420p -movflags +faststart -f mp4 "$dst"
done
rm -rf "$P"
ls -la "$OUT"
