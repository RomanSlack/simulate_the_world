#!/bin/bash
# Shimmer at grazing angles (lead request after water-rivers-0009): lossless 2 s pan at eye
# height over valley creeks 1 to 5 km away, arms rivers off, on with the isotropic footprint
# (STW_RIVERS_ANISO=0, as 0004) and on with the elliptic one (default). Flicker second
# difference d2 (grass-0002 metric) on the creek pixels, over the pan frames only. No TAA.
#   tools/remote layers/water-rivers/tools/grazing_pan.sh   (CARGO_TARGET_DIR set, build done)
set -u
O=out/grazing; mkdir -p $O
B=$CARGO_TARGET_DIR/release
for arm in off iso ell; do
  X="--rivers"; E=""
  [ $arm = off ] && X=""
  [ $arm = iso ] && E=STW_RIVERS_ANISO=0
  env $E STW_RECORD_CRF=0 tools/gpu-lock --shared timeout 280 $B/stw --headless --no-hud --size 1920x1080 --utc 2012-06-25T21:00 \
    --trees --grass --materials analytic $X --path layers/water-rivers/tools/grazing-pan.path.toml --frames 0:150 \
    --record $O/pan-$arm.mp4 > $O/pan-$arm.log 2>&1 || tail -3 $O/pan-$arm.log
done
python3 - "$O" <<'PY'
import json, subprocess, sys
import numpy as np
O = sys.argv[1]
fr = {}
for arm in ('off', 'iso', 'ell'):
    v = f'{O}/pan-{arm}.mp4'
    w, h = map(int, subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height', '-of', 'csv=p=0', v], capture_output=True, text=True, check=True).stdout.strip().split(',')[:2])
    raw = subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', v, '-f', 'rawvideo', '-pix_fmt', 'gray', '-'], capture_output=True, check=True).stdout
    fr[arm] = np.frombuffer(raw, np.uint8).reshape(-1, h, w)[-102:].astype(np.float32)  # the pan (100 frames at 50 fps, + 2 still)
# creek pixels: where either rivers arm differs from off, per frame (the pan moves them)
out = {'frames': int(fr['off'].shape[0])}
masks = np.maximum(np.abs(fr['iso'] - fr['off']), np.abs(fr['ell'] - fr['off'])) > 3
m2 = masks[1:-1] | masks[:-2] | masks[2:]
out['creek_px_per_frame'] = round(float(masks.sum(axis=(1, 2)).mean()), 1)
for arm, f in fr.items():
    d2 = np.abs(f[1:-1] - 0.5 * (f[:-2] + f[2:]))
    out[arm] = {'d2_all': round(float(d2.mean()), 3), 'd2_creek': round(float(d2[m2].mean()), 3),
                'd2_8_creek': round(float((d2[m2] > 8).mean()), 4)}
print(json.dumps(out))
json.dump(out, open(f'{O}/grazing_flicker.json', 'w'))
PY
for arm in off iso ell; do
  ffmpeg -loglevel error -y -i $O/pan-$arm.mp4 -c:v libx264 -crf 22 -pix_fmt yuv420p -vf scale=960:-2 $O/pan-$arm.small.mp4 && rm -f $O/pan-$arm.mp4
done
