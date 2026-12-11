#!/usr/bin/env bash
# A/B timing of clouds_bench configurations on fixed frame windows of a path, one exclusive
# tools/gpu-lock hold per configuration (each well under a minute). Run on the pod through
# tools/remote; prints one summary line per (window, configuration).
#
#   layers/clouds/tools/time_ab.sh TAG PATH FROM TO "ARGS" ["ARGS"...]
set -euo pipefail
cd "$(dirname "$0")/../../.."
tag=$1 path=$2 from=$3 to=$4
shift 4
bin=${CARGO_TARGET_DIR:-target}/release/examples/clouds_bench
out=${STW_DATA:-/data/stw}/derived/clouds/bench/time
mkdir -p "$out"
k=0
for args in "$@"; do
  json=$out/ab-$tag-$k.json
  # shellcheck disable=SC2086
  tools/gpu-lock timeout 240 "$bin" time --path "$path" --from "$from" --to "$to" --vel-fd --json "$json" $args > /dev/null 2>&1 || echo "run $k failed"
  python3 - "$json" "$args" <<'EOF'
import json, sys
d = json.load(open(sys.argv[1]))
fr = d["frames"]
full = [r[2] for r in fr if r[3] >= 0.95 * d["max_mhz"]]
def p(v, q):
    v = sorted(v)
    return v[round((len(v) - 1) * q)] if v else float("nan")
print(f"{sys.argv[2] or 'default':40s} frames {len(fr)} full-clock {len(full)}  p50 {p(full, .5):.3f}  p95 {p(full, .95):.3f}  p99 {p(full, .99):.3f}  max {p(full, 1):.3f} ms  nonfinite {d['nonfinite']['pixels']}")
EOF
  k=$((k + 1))
done
