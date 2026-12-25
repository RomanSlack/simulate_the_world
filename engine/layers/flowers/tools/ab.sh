#!/bin/bash
# On a pod: the same binary with the flower savings on (a) and off (b, c = b again, the noise),
# fixed exposure; prints mean and largest difference in 8-bit levels and the flower passes' p50.
#   layers/flowers/tools/ab.sh OUT POSE...      OFF="STW_X=0 ..." chooses the switches
set -uo pipefail
# Raw pictures stay on the pod under /root/ff-out; only small JPGs land in OUT (synced back).
OUT=$(realpath -m "$1"); shift; RAW=/root/ff-out/$(basename "$OUT"); mkdir -p "$OUT" "$RAW"
BIN=$CARGO_TARGET_DIR/release/stw
F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
P=40.701214,-111.858794
OFF=${OFF:-STW_FLOWERS_LEAN=0 STW_FLOWERS_SKIP=0 STW_FLOWERS_HIGH=0 STW_FLOWERS_VIEW=0 STW_FLOWERS_FIELD=0}
pose() {
  case $1 in
    owner) echo "--stand $P,156,2 --utc 2012-06-25T21:00 $F";;
    owner-ground) echo "--stand $P,156,-35 --utc 2012-06-25T21:00 $F";;
    owner-lowsun) echo "--stand $P,120,4 --utc 2012-06-26T01:45 $F";;
    valley-trees) echo "--stand $P,200,1 --fov 15 --utc 2012-06-25T21:00 $F";;
    olympus-air) echo "--stand 40.6560,-111.7900,95,-8 --eye 300 --fov 45 --utc 2012-06-26T00:30 $F";;
    albion-down) echo "--stand 40.5800,-111.6150,200,-35 --utc 2012-07-19T18:30 $F";;
    albion-[0-9]*) echo "--stand 40.5800,-111.6150,200,-89 --eye ${1#albion-} --fov 40 --utc 2012-07-19T18:30 $F";;
    blanche) echo "--scene blanche-golden $F";;
    snow) echo "--scene fresh-snow $F";;
    vv*) python3 -c "
import json;v=json.load(open('bench/mountains/views.json'))['$1'];p=v['pose']
print('--stand %.6f,%.6f,%.3f,%.3f --eye %.2f --fov %.4f --utc %s $F'%(p['lat'],p['lon'],p['heading_true'],p['pitch'],p['hag'],p['fov_v_deg'],v['utc'])+(' --aod %s'%v['aod550'] if 'aod550' in v else ''))";;
    *) echo "--scene $1";;
  esac
}
one() { # dir, env, pose
  mkdir -p "$1"
  env $2 tools/gpu-lock --shared timeout 200 "$BIN" --headless --no-hud --per-pass --stats "$1/stats.jsonl" --shots 0 --shots-dir "$1" --warm "${WARM:-120}" --size 1920x1080 --exif 8,0.004,100 $(pose "$3") > "$1/log.txt" 2>&1 || echo "FAIL $1: $(tail -2 "$1/log.txt")"
}
for p in "$@"; do
  one "$RAW/$p/a" "STW_NONE=1" "$p"; one "$RAW/$p/b" "$OFF" "$p"; one "$RAW/$p/c" "$OFF" "$p"
  # a pair counts only when the light and the exposure agree
  [ "$(for k in a b c; do grep -h "^stw: light" "$RAW/$p/$k/log.txt" | tail -1; done | sort -u | wc -l)" = 1 ] || { echo "$p: NOT A PAIR, light or pre-exposure differs"; grep -h "^stw: light" "$RAW/$p"/?/log.txt; }
  python3 - "$RAW/$p" "$p" "$OUT" <<'PY'
import sys, numpy as np
from PIL import Image
d, p, out = sys.argv[1:]
im = {k: np.asarray(Image.open(f"{d}/{k}/shot-00000.ppm").convert("RGB")).astype(int) for k in "abc"}
def diff(x, y):
    e = abs(im[x] - im[y]); return "mean %.3f max %d, over 8: %d px" % (e.mean(), e.max(), (e.max(2) > 8).sum())
print(f"{p}: on-off {diff('a','b')} | off-off {diff('b','c')}")
for k in "ab": Image.fromarray(im[k].astype("uint8")).save(f"{out}/{p}-{k}.jpg", quality=85)
import json, statistics
def p50(k):
    r = [json.loads(l) for l in open(f"{d}/{k}/stats.jsonl")]
    r = [x["passes"] for x in r if x["type"] == "gpu"][-60:]
    return {n: statistics.median(x.get(n, 0.0) for x in r) for n in {n for x in r for n in x} if n.startswith("flowers")}
t = {k: p50(k) for k in "abc"}
print("   p50 ms, shared GPU, on / off / off:", ", ".join("%s %s" % (n, " / ".join("%.3f" % t[k].get(n, 0.0) for k in "abc")) for n in sorted(set().union(*t.values()))))
PY
done
