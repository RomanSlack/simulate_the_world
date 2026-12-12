#!/bin/bash
# terrain-0024: vv014 renders at the solved pose, fixed exposure (pod, shared lock).
# Usage: [PAGES=height pages dir] vv014_split_shots.sh OUT "name|SET[=AS]|flags" ...
# SET: render with an STW_DATA symlink root holding only v1 and albedo set SET (named AS).
set -uo pipefail
export PAGES
OUT=$1; shift
cargo build --release -p stw-app 2>&1 | grep -E "^error" -A5
BIN=$CARGO_TARGET_DIR/release/stw
alt() { # alt STW_DATA root holding only v1 plus albedo set $1
  R=/workspace/stw-alt-${1/=/-as-}; [ -d $R ] && { echo $R; return; }
  mkdir -p $R/derived/terrain/albedo
  for e in /workspace/stw/*; do [ "$(basename $e)" = derived ] || ln -s $e $R/; done
  for e in /workspace/stw/derived/*; do [ "$(basename $e)" = terrain ] || ln -s $e $R/derived/; done
  for e in /workspace/stw/derived/terrain/*; do [ "$(basename $e)" = albedo ] || ln -s $e $R/derived/terrain/; done
  ln -s /workspace/stw/derived/terrain/albedo/v1 $R/derived/terrain/albedo/; ln -s /workspace/stw/derived/terrain/albedo/${1%%=*} $R/derived/terrain/albedo/${1#*=}
  echo $R; }
for v in "$@"; do
  IFS='|' read -r name set flags <<< "$v"
  D=/workspace/stw; [ -n "$set" ] && D=$(alt $set)
  mkdir -p $OUT/$name
  STW_DATA=$D STW_TERRAIN_PAGES=${PAGES:-} tools/gpu-lock --shared timeout 300 $BIN --headless --no-hud --materials analytic --no-forest \
    --stand 40.684627,-111.79797,145.627,14.637 --eye 5 --fov 16.342 --size 1920x1285 --utc 2008-06-12T00:52 \
    --exif 11,0.008,100 --warm 64 --shots 0 --shots-dir $OUT/$name $flags > $OUT/$name/log.txt 2>&1 || echo "$name failed"
  grep -h "land albedo" $OUT/$name/log.txt | head -1
done
