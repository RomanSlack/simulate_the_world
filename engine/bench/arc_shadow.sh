#!/bin/bash
# Mountain shadow on the valley floor at sunrise, with and without arc pages (hour-0630), against
# rays cast through the same terrain. On the pod, after building stw and the example shadow-ref:
#   tools/remote bench/arc_shadow.sh OUT_DIR
# Per view: OUT/<view>-{16,arc}.jpg and one line of errors of light.sun_vis per picture.
set -uo pipefail
OUT=$(realpath -m "$1"); mkdir -p "$OUT"
BIN=$CARGO_TARGET_DIR/release
view() { # name, utc, stand, eye, fov
  for a in 16 arc; do
    local d=$OUT/$1-$a; mkdir -p "$d"
    STW_HZ_ARC=$([ $a = arc ] && echo 1 || echo 0) STW_DUMP_LIGHT=8 tools/gpu-lock --shared timeout 200 "$BIN/stw" --headless --no-hud --shots 0 \
      --shots-dir "$d" --warm "${WARM:-300}" --utc "$2" --stand "$3" --eye "$4" --fov "$5" --size 1280x720 \
      --trees --grass --shrubs --rock --forest --materials analytic > "$d/log.txt" 2>&1 || { echo "FAIL $1-$a"; tail -3 "$d/log.txt"; return; }
  done
  "$BIN/examples/shadow-ref" "$OUT/$1-arc/shot-00000" --stride 6 --min-dist 300 --fp-level 0 2>> "$OUT/ref.log"
  python3 - "$OUT" "$1" <<'P'
import sys, json, numpy as np
from PIL import Image
o, v = sys.argv[1:]
s = lambda a: f'{o}/{v}-{a}/shot-00000'
j = json.load(open(s('arc') + '.view.json')); w, h = j['w'], j['h']
ref = np.fromfile(s('arc') + '.ref.f32', 'f4').reshape(6, h, w)
ok = np.isfinite(ref[0]) & (ref[1] > 0)  # ground that faces the sun
for a in ('16', 'arc'):
    e = np.fromfile(s(a) + '.sunvis.f32', 'f4').reshape(h, w, -1)[..., 0]
    d = np.abs(e - ref[0])[ok]
    print(f'{v} {a:3}: {ok.sum()} rays, lit {ref[0][ok].mean():.3f}, engine {e[ok].mean():.3f}, mean |error| {d.mean():.4f}, wrong side {(d > .5).mean():.4f}')
    Image.open(s(a) + '.ppm').save(f'{o}/{v}-{a}.jpg', quality=88)
P
}
view floor-0630 2026-07-15T12:30 40.6600,-111.9300,250,-18 1500 60
view floor-0640 2026-07-15T12:40 40.6300,-111.9200,300,-18 1500 60
view floor-2020 2026-07-16T02:20 40.6600,-111.9300,120,-18 1500 60
