#!/usr/bin/env bash
# Render every cumulus-box reference pass, 4 minutes per GPU-lock hold so exclusive timing
# runs of other agents can interleave (tools/gpu-lock --shared). Resumable: rerun to continue.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
PY=${PY:-/data/stw/.venv/bin/python}
LOCK="$HERE/../../../../tools/gpu-lock"
until "$PY" "$HERE/cumulus_ref.py" done; do
  "$LOCK" --shared "$PY" "$HERE/cumulus_ref.py" render 240 || sleep 30
  sleep 3
done
