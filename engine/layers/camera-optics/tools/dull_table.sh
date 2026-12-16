#!/bin/bash
# camera-optics-0010: dull_metrics over every matched view of a dull_shots.sh run.
#   layers/camera-optics/tools/dull_table.sh SHOTS_DIR OUT_DIR
set -euo pipefail
B=${1:?shots}; O=${2:?out}; T=$(dirname "$0"); P=${STW_DATA:-/data/stw}/refs/valley-view/photos
mkdir -p "$O"
for v in "vv014 5.6,0.008,100" "vv003 9,0.003125,80" "vv010 8.3,0.0025,80" "vv002 5.6,0.0025,80" "vv007 3,0.002,80" "owner 3,0.002,80 vv007"; do
  set -- $v; ph=${3:-$1}
  [ -f "$B/$1_auto.png" ] && python3 -I "$T/dull_metrics.py" "$B/$1_auto.png" "$B/$1_auto.stats.jsonl" "$P/$ph.jpg" --exif "$2" --json "$O/$1.json" > /dev/null
done
python3 -I - "$O" <<'PY'
import json, sys, os
o = sys.argv[1]
for v in ['vv014', 'vv003', 'vv010', 'vv002', 'vv007', 'owner']:
    f = f'{o}/{v}.json'
    if not os.path.exists(f):
        continue
    d = json.load(open(f))
    print(f"== {v}  EV engine {d['engine_ev100']:.2f} photo {d['photo_ev100']:.2f}")
    for s in ['photo', 'engine']:
        x = d[s]; g = x.get('ground_display', {}); lc = x.get('local_contrast_L', {})
        print(f" {s:6} frac " + ' '.join(f"{k}{w:.2f}" for k, w in x['frac'].items()) +
              f" | L p1 {g.get('L_p1', 0):5.1f} p5 {g.get('L_p5', 0):5.1f} p50 {g.get('L_p50', 0):5.1f} p95 {g.get('L_p95', 0):5.1f} Y95/5 {g.get('Y_p95_over_p5', 0):5.1f} lin95/5 {x.get('ground_linear_p95_over_p5', 0):5.1f} Cmean {g.get('C_mean', 0):4.1f}"
              + " | LC " + ' '.join(f"{lc[k]:.2f}" if lc.get(k) else '-' for k in ['2', '4', '8', '16', '32', '64']))
        for r, y in x['regions'].items():
            print(f"     {r:5} L {y['L']:5.1f} a {y['a']:6.1f} b {y['b']:6.1f} C {y['C']:5.1f} linsat {y['lin_sat']:.3f} radG {y['rad_G']:7.2f} /sky {y['rad_G_over_sky'] or 0:.2f} rgb {y['rad_rgb_norm']}")
PY
