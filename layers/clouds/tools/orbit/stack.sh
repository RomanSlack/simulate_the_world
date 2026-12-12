#!/bin/bash
# clouds-0021 orbit-cloud scorecard renders (live engine, headless), run on the pod through
# tools/remote; each render is its own short shared gpu-lock hold.
#   stack.sh OUT TAG [extra stw flags...]
# OUT/TAG/{on,off}: nadir stack (make_path.py) over the Colorado spot at the Dive instant with
# the matching ERA5 hour, fixed exposure (EV100 15) and daylight white balance (PPM only:
# STW_DUMP_LIGHT needs --rock). OUT/TAG/ground: the same spot
# from the ground (--stand, Valley View profile). OUT/TAG/dive: Dive frames 1200 and 1400 at the
# time-slider audit's sunset (clouds-0014's stair-step blocks); SKIP_EXTRA=1 skips those two.
# Settings experiments: STW_CLOUDS_SETTINGS=key=value,... (pass.rs apply_overrides).
set -uo pipefail
OUT=$1 TAG=$2; shift 2
D=layers/clouds/tools/orbit
CARGO_BUILD_JOBS=24 nice -n 10 cargo build --release -p stw-app 2>&1 | grep -E "^error|Finished"
BIN=$CARGO_TARGET_DIR/release/stw
# Spot, instant and snapshot (defaults: the Dive target over the Wasatch at the June snapshot hour, the scorecard's
# primary stack; the Colorado Dive-date stack is SPOT=colorado LAT=38.5 LON=-106.0
# UTC=2026-10-01T22:30 SNAP=era5-2026-10-01T22, but its terrain is a placeholder there).
SPOT=${SPOT:-wasatch} LAT=${LAT:-40.65} LON=${LON:--111.80}
UTC=${UTC:-2012-06-25T18:00}
SNAP=${SNAP:-era5-2012-06-25T18}
python3 $D/make_path.py $D/$SPOT-nadir.path.toml $LAT $LON
COMMON=(--headless --no-hud --size 960x540 --utc $UTC --clouds-snapshot $SNAP --exif 8,0.002,100 --wb d65 --no-vignetting)
mkdir -p $OUT/$TAG
for mode in on off; do
  [ -s $OUT/$TAG/$mode/shot-00850.ppm ] && continue
  CL=(); [ $mode = on ] && CL=(--clouds)
  tools/gpu-lock --shared timeout -k 10 400 $BIN "${COMMON[@]}" "${CL[@]}" --path $D/$SPOT-nadir.path.toml \
    --shots 50,250,450,650,850 --warm 48 --shots-dir $OUT/$TAG/$mode "$@" > $OUT/$TAG/$mode.log 2>&1 || echo "stack $mode failed"
done
[ -n "${SKIP_EXTRA:-}" ] || [ -s $OUT/$TAG/ground/shot-00000.ppm ] || tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --size 960x540 --utc $UTC --clouds-snapshot $SNAP --clouds \
  --stand $LAT,$LON,0,35 --eye 2 --fov 90 --shots 0 --warm 64 --shots-dir $OUT/$TAG/ground "$@" > $OUT/$TAG/ground.log 2>&1 || echo "ground failed"
[ -n "${SKIP_EXTRA:-}" ] || [ -s $OUT/$TAG/dive/shot-01400.ppm ] || tools/gpu-lock --shared timeout -k 10 300 $BIN --headless --no-hud --size 960x540 --utc 2026-10-02T01:00 --clouds \
  --shots 1200,1400 --warm 30 --shots-dir $OUT/$TAG/dive "$@" > $OUT/$TAG/dive.log 2>&1 || echo "dive failed"
grep -hE "panic|error" $OUT/$TAG/*.log | head -5
ls $OUT/$TAG/*/ | head -40
