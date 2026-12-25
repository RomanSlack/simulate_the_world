#!/bin/bash
# water-rivers-0004 on the pod, one session: build, CPU vs GPU coverage probe, live-engine
# A/B stills (rivers off / on / coverage debug) at three views, then the rivers GPU time at
# the close view (exclusive lock, SM clock sampled every 100 ms).
#   STW_PUSH_DATA="derived/water-rivers/bake" tools/remote layers/water-rivers/tools/river_shots.sh
# Each engine run is one short lock hold with a timeout. SKIP="build probe shots pan time" skips steps.
set -u
O=out/rivers
mkdir -p $O
B=$CARGO_TARGET_DIR/release
SIZE=${SIZE:-1920x1080}
UTC=${UTC:-2012-06-25T21:00}
COMMON="--headless --no-hud --size $SIZE --utc $UTC --trees --grass --materials analytic"
skip() { case " ${SKIP:-} " in *" $1 "*) return 0 ;; esac; return 1; }
if ! skip build; then
  nice -n 10 cargo build --release -p stw-app -p stw-water-rivers 2>&1 | grep -E "^(error|warning: unused)|Finished" | tail -5; [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered" >&2; exit 1; }
fi
if ! skip probe; then
  tools/gpu-lock --shared timeout 120 $B/rivers-probe | tee $O/probe.json
  tools/gpu-lock --shared timeout 120 $B/rivers-probe --camera 40.6700,-111.8300,1500 | tee $O/probe_far.json
fi
# views: name, warm frames, --stand args (and extra flags)
VIEWS=(
  "owner|90|--stand 40.701214,-111.858794,156,2"
  "b4_bank|90|--stand 40.622750,-111.754933,45,-12"
  "b3_above|90|--stand 40.622750,-111.754933,45,-40 --eye 60"
)
if ! skip shots; then
  for v in "${VIEWS[@]}"; do
    IFS='|' read -r name warm args <<< "$v"
    for arm in off on debug; do
      X=""; E=""
      [ $arm != off ] && X=--rivers
      [ $arm = debug ] && E=STW_RIVERS_DEBUG=1
      env $E tools/gpu-lock --shared timeout 280 nice -n 5 $B/stw $COMMON $X $args --warm $warm --shots 0 --shots-dir $O/${name}_$arm \
        > $O/${name}_$arm.log 2>&1
      grep -E "rivers from|WARN|panick" $O/${name}_$arm.log | head -3
    done
  done
fi
# Shimmer (ADR 0010 rule 10): lossless recording of a 2 s pan 60 m above the creek, rivers
# off and on; flicker second difference d2 (grass-0002 metric) over the pan frames only.
if ! skip pan; then
  for arm in off on; do
    X=""; [ $arm = on ] && X=--rivers
    STW_RECORD_CRF=0 tools/gpu-lock --shared timeout 280 $B/stw --headless --no-hud --size $SIZE --utc $UTC --trees --grass --materials analytic \
      $X --path layers/water-rivers/tools/bcc-pan.path.toml --frames 0:300 --record $O/pan-$arm.mp4 > $O/pan-$arm.log 2>&1 || tail -3 $O/pan-$arm.log
  done
  python3 - "$O" <<'PY'
import json, subprocess, sys
import numpy as np
O = sys.argv[1]
fr = {}
for arm in ('off', 'on'):
    v = f'{O}/pan-{arm}.mp4'
    w, h = map(int, subprocess.run(['ffprobe', '-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height', '-of', 'csv=p=0', v], capture_output=True, text=True, check=True).stdout.strip().split(',')[:2])
    raw = subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', v, '-f', 'rawvideo', '-pix_fmt', 'gray', '-'], capture_output=True, check=True).stdout
    fr[arm] = np.frombuffer(raw, np.uint8).reshape(-1, h, w)[-130:].astype(np.float32)  # the pan (+ 10 still frames)
# water pixels: where the two arms differ in the first pan frame
mask = np.abs(fr['on'][0] - fr['off'][0]) > 4
out = {'frames': int(fr['on'].shape[0]), 'water_px_share': round(float(mask.mean()), 4)}
for arm, f in fr.items():
    d2 = np.abs(f[1:-1] - 0.5 * (f[:-2] + f[2:]))
    out[arm] = {'d2_all': round(float(d2.mean()), 3), 'd2_8_all': round(float((d2 > 8).mean()), 4),
                'd2_water': round(float(d2[:, mask].mean()), 3), 'd2_8_water': round(float((d2[:, mask] > 8).mean()), 4)}
print(json.dumps(out))
json.dump(out, open(f'{O}/pan_flicker.json', 'w'))
PY
  for arm in off on; do
    ffmpeg -loglevel error -y -i $O/pan-$arm.mp4 -c:v libx264 -crf 22 -pix_fmt yuv420p -vf scale=960:-2 $O/pan-$arm.small.mp4 && rm -f $O/pan-$arm.mp4
  done
fi
if ! skip time; then
  for arm in off on; do
    X=""; [ $arm = on ] && X=--rivers
    tools/gpu-lock timeout 280 bash -c "nvidia-smi --query-gpu=timestamp,clocks.sm --format=csv,noheader,nounits -lms 100 > $O/clk-$arm.csv & P=\$!; $B/stw $COMMON $X --stand 40.622750,-111.754933,45,-12 --warm 400 --shots 0 --shots-dir $O/time_$arm --per-pass --stats $O/time-$arm.jsonl > $O/time-$arm.log 2>&1; kill \$P"
  done
  nvidia-smi --query-gpu=name --format=csv,noheader
  python3 - "$O" <<'PY'
import json, sys, numpy as np
O = sys.argv[1]
for arm in ('off', 'on'):
    clk = [float(l.split(',')[1]) for l in open(f'{O}/clk-{arm}.csv') if l.count(',') == 1 and l.split(',')[1].strip().isdigit()]
    fr = [x for x in map(json.loads, open(f'{O}/time-{arm}.jsonl')) if x.get('type') == 'gpu'][50:]
    riv = np.array([x['passes'].get('water.rivers', np.nan) for x in fr])
    tot = np.array([sum(x['passes'].values()) for x in fr])
    pk = max(clk) if clk else 0
    full = 100.0 * np.mean([c >= 0.9 * pk for c in clk]) if clk else 0
    r = f'water.rivers p50 {np.nanpercentile(riv, 50):.4f} p99 {np.nanpercentile(riv, 99):.4f} ms' if np.isfinite(riv).any() else 'no water.rivers'
    print(f'{arm}: frames {len(fr)}, peak SM {pk:.0f} MHz, {full:.0f}% samples >= 90% peak | {r} | all passes p50 {np.percentile(tot, 50):.3f} p99 {np.percentile(tot, 99):.3f} ms')
PY
fi
