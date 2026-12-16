#!/usr/bin/env bash
# S10b on the cloud pod: build, then the quality side of each step (py/speed_step.py)
#   tools/remote spikes/s10-ground-surface/remote_quality.sh COMMIT "TAG|hypothesis|args" ...
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release 2>&1 | tail -1
export S10_BIN=$CARGO_TARGET_DIR/release/s10-ground-surface S10_COMMIT=$1
shift
PY=${S10_PY:-/workspace/venv-s10b/bin/python}
for spec in "$@"; do
  IFS='|' read -r tag hyp args <<< "$spec"
  echo "== $tag $args $(date +%T)"
  $PY -I py/speed_step.py "$tag" "$hyp" --redo -- $args > /dev/null
  $PY -I -c "import json; d=json.load(open('../../out/s10/step_$tag.json')); print({k: d.get(k) for k in ['realism_dev','realism_heldout','cons_mean_abs_bias','cons_worst_abs_bias','cons_block_p95_mean','cons_self_mean_abs_bias','cons_self_worst_abs_bias','cons_self_block_p95_mean','img_diff_vs_base']})"
done
