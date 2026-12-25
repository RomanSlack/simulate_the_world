#!/bin/bash
# shrubs: live-engine stills for A/B on the pod (tools/remote layers/shrubs/tools/views.sh OUT [arms...]).
# Arms: name=extra-flags (ENV:K=V for env). Renders vv014 (bench/mountains pose, --warm 400) and the
# owner view (tools/valley-view-live pose, 2012-06-25T21:00) for each arm. Shared GPU lock per still.
set -uo pipefail
OUT=$1; shift
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8; [ "${PIPESTATUS[0]}" = 0 ] || { echo "BUILD FAILED, nothing rendered" >&2; exit 1; }
BIN=$CARGO_TARGET_DIR/release/stw
VIEWS=${VIEWS:-"vv014 owner"}
WARM=${WARM:-400}
for arm in "$@"; do
  name=${arm%%=*}; spec=${arm#*=}
  envs=(); flags=()
  for t in $spec; do if [[ $t == ENV:* ]]; then envs+=("${t#ENV:}"); else flags+=("$t"); fi; done
  for v in $VIEWS; do
    d=$OUT/$name/$v; mkdir -p $d
    if [ $v = owner ]; then
      vf=(--stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --size 1920x1080 --trees --grass --materials analytic)
    else
      vf=($(python3 - "$v" <<'PY'
import json, sys
v = json.load(open("bench/mountains/views.json"))[sys.argv[1]]; p = v["pose"]; W, H = v["size"]
print(f'--stand {p["lat"]:.6f},{p["lon"]:.6f},{p["heading_true"]:.3f},{p["pitch"]:.3f} --eye {p["hag"]:.2f} --fov {p["fov_v_deg"]:.4f} --size {W}x{H} --utc {v["utc"]}' + (f' --aod {v["aod550"]}' if "aod550" in v else '') + ' --materials analytic --trees --forest --rock')
PY
))
    fi
    t0=$(date +%s)
    env "${envs[@]}" STW_NOOP=1 tools/gpu-lock --shared timeout -k 10 600 "$BIN" --headless --no-hud --shots 0 --shots-dir $d --stats $d/stats.jsonl --warm $WARM "${vf[@]}" "${flags[@]}" > $d/log.txt 2>&1 || { echo "FAIL $name $v"; tail -5 $d/log.txt; }
    echo "$name $v $(( $(date +%s) - t0 )) s"
  done
done
